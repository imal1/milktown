//! AppKit selection fixture for the single-threaded, headless GPUI harness.
//! Only the panel factories are substituted. The native completion handler,
//! main queue, Rust job and editor commands all run as in the application.
use super::{Harness, mac};
use block2::DynBlock;
use objc2::{
    ClassType, MainThreadMarker, class, define_class, msg_send,
    rc::Retained,
    runtime::{AnyClass, Imp, Method, NSObject},
    sel,
};
use objc2_foundation::{NSArray, NSString, NSURL};
use serde_json::json;
use std::{
    cell::RefCell,
    path::Path,
    time::{Duration, Instant},
};

#[derive(Default)]
struct Selection {
    urls: Vec<Retained<NSURL>>,
    open: bool,
    files: bool,
    folders: bool,
    multiple: bool,
    done: bool,
}
thread_local! {
    static CHOICE: RefCell<Selection> = RefCell::default();
}

define_class!(
    #[unsafe(super(NSObject))]
    struct TestPanel;

    impl TestPanel {
        #[unsafe(method_id(openPanel))]
        fn open() -> Retained<Self> {
            CHOICE.with_borrow_mut(|p| p.open = true);
            // SAFETY: TestPanel has no ivars and inherits NSObject's initializer.
            unsafe { msg_send![TestPanel::class(), new] }
        }

        #[unsafe(method_id(savePanel))]
        fn save() -> Retained<Self> {
            // SAFETY: TestPanel has no ivars and inherits NSObject's initializer.
            unsafe { msg_send![TestPanel::class(), new] }
        }

        #[unsafe(method(isKindOfClass:))]
        fn kind(&self, class: &AnyClass) -> bool {
            class == class!(NSOpenPanel) && CHOICE.with_borrow(|p| p.open)
                || class == class!(NSSavePanel) || class == class!(NSObject) || class == Self::class()
        }

        #[unsafe(method(setCanChooseDirectories:))]
        fn folders(&self, on: bool) { CHOICE.with_borrow_mut(|p| p.folders = on); }
        #[unsafe(method(setCanChooseFiles:))]
        fn files(&self, on: bool) { CHOICE.with_borrow_mut(|p| p.files = on); }
        #[unsafe(method(setAllowsMultipleSelection:))]
        fn multiple(&self, on: bool) { CHOICE.with_borrow_mut(|p| p.multiple = on); }
        #[unsafe(method(setNameFieldStringValue:))]
        fn name(&self, _name: &NSString) {}
        #[unsafe(method(setCanCreateDirectories:))]
        fn create(&self, _allow: bool) {}
        #[unsafe(method(setDirectoryURL:))]
        fn directory(&self, _folder: &NSURL) {}

        #[unsafe(method_id(URL))]
        fn url(&self) -> Option<Retained<NSURL>> {
            CHOICE.with_borrow(|p| p.urls.first().cloned())
        }
        #[unsafe(method_id(URLs))]
        fn urls(&self) -> Retained<NSArray<NSURL>> {
            CHOICE.with_borrow(|p| NSArray::from_retained_slice(&p.urls))
        }
        #[unsafe(method(beginWithCompletionHandler:))]
        fn begin(&self, handler: &DynBlock<dyn Fn(isize)>) {
            let ok = CHOICE.with_borrow_mut(|p| {
                p.done = true;
                !p.urls.is_empty()
            });
            handler.call((isize::from(ok),));
        }
    }
);

struct Factory(&'static Method, Imp);
impl Factory {
    fn replace(class: &'static AnyClass, selector: objc2::runtime::Sel) -> Self {
        let method = class.class_method(selector).unwrap();
        let factory = TestPanel::class().class_method(selector).unwrap();
        // SAFETY: Both factory methods take no arguments and return a +0 object.
        // Only the harness's main-thread AppKit bridge uses them in this scope.
        Self(method, unsafe {
            method.set_implementation(factory.implementation())
        })
    }
}
impl Drop for Factory {
    fn drop(&mut self) {
        // SAFETY: This is the original implementation of this very method.
        unsafe { self.0.set_implementation(self.1) };
    }
}

/// Run one editor command with the given selection. An empty selection cancels.
pub(crate) fn pick(h: &mut Harness, action: &str, paths: &[&Path]) {
    assert!(MainThreadMarker::new().is_some());
    assert_eq!(
        std::env::var("MILKTOWN_TEST_CLIPBOARD").as_deref(),
        Ok("isolated")
    );
    h.apply(|_, w, _| assert_eq!(mac::invoke(Some(w), "window", json!({})), 0));
    let home = milktown::storage::root().canonicalize().unwrap();
    assert_eq!(
        home.parent(),
        Some(std::env::temp_dir().canonicalize().unwrap().as_path())
    );
    assert!(
        home.file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("milktown-tests-")
    );
    let mut choice = Selection::default();
    for path in paths {
        assert!(path.is_absolute() && !path.is_symlink());
        let resolved = if path.exists() {
            path.canonicalize().unwrap()
        } else {
            path.parent()
                .unwrap()
                .canonicalize()
                .unwrap()
                .join(path.file_name().unwrap())
        };
        assert!(resolved.starts_with(&home));
        choice.urls.push(NSURL::fileURLWithPath(&NSString::from_str(
            resolved.to_str().unwrap(),
        )));
    }
    CHOICE.replace(choice);
    let _open = Factory::replace(class!(NSOpenPanel), sel!(openPanel));
    let _save = Factory::replace(class!(NSSavePanel), sel!(savePanel));
    h.act(action);
    let deadline = Instant::now() + Duration::from_secs(5);
    while !CHOICE.with_borrow(|p| p.done) {
        assert!(Instant::now() < deadline, "No panel for {action}");
        mac::call("pump", json!({"seconds":0.01}));
    }
    let panel = CHOICE.take();
    assert!(panel.multiple || paths.len() <= 1);
    for path in paths {
        if panel.open {
            assert!(panel.files && path.is_file() || panel.folders && path.is_dir());
        } else {
            assert!(!path.is_dir());
        }
    }
    h.apply(|ed, w, cx| ed.tick(w, cx));
    h.draw();
}

/// Fail if an action tries to present a native Save As panel.
pub(crate) fn without_save_panel<R>(h: &mut Harness, action: impl FnOnce(&mut Harness) -> R) -> R {
    assert!(MainThreadMarker::new().is_some());
    assert_eq!(
        std::env::var("MILKTOWN_TEST_CLIPBOARD").as_deref(),
        Ok("isolated")
    );
    h.apply(|_, w, _| assert_eq!(mac::invoke(Some(w), "window", json!({})), 0));
    CHOICE.take();
    let _save = Factory::replace(class!(NSSavePanel), sel!(savePanel));
    let result = action(h);
    // mt_submit queues panel presentation on the AppKit main thread.
    mac::call("pump", json!({"seconds":0.02}));
    assert!(!CHOICE.take().done, "unexpected Save As panel");
    result
}
