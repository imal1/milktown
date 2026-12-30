//! Only the system calls are substituted, within this single test process.
//! The editor and native completion handlers use the actual AppKit bridge.
use super::{Harness, mac, notice, pick, replace};
use objc2::{
    ClassType, MainThreadMarker, class, define_class, msg_send,
    rc::Retained,
    runtime::{AnyObject, Imp, Method, NSObject, Sel},
    sel,
};
use objc2_foundation::{NSString, NSURL};
use serde_json::json;
use std::{fs, path::Path, time::Duration};

define_class!(
    #[unsafe(super(NSObject))]
    struct TransferSystem;

    impl TransferSystem {
        #[unsafe(method(URLForApplicationWithBundleIdentifier:))]
        fn unavailable(&self, _id: Option<&NSString>) -> *mut NSURL {
            std::ptr::null_mut()
        }

        #[unsafe(method(trashItemAtURL:resultingItemURL:error:))]
        fn trash(&self, url: Option<&NSURL>, output: *mut *mut NSURL, _error: *mut *mut NSObject) -> bool {
            if let Some(url) = move_fixture(url) {
                if !output.is_null() {
                    // SAFETY: The non-null Cocoa out parameter receives a +0 URL.
                    unsafe { *output = Retained::autorelease_ptr(url) };
                }
                true
            } else {
                false
            }
        }
    }
);

fn move_fixture(url: Option<&NSURL>) -> Option<Retained<NSURL>> {
    let path = url?.path()?.to_string();
    let root = milktown::storage::root()
        .canonicalize()
        .ok()?
        .join("图片传输");
    let source = Path::new(&path);
    if source != root.join("回收.png") && source != root.join("侧栏/草稿.md") {
        return None;
    }
    let target = root.join("模拟回收").join(source.file_name()?);
    if target.exists() {
        return None;
    }
    fs::rename(source, &target).ok()?;
    Some(NSURL::fileURLWithPath(&NSString::from_str(
        target.to_str()?,
    )))
}

struct Substitute(&'static Method, Imp);

impl Substitute {
    fn install(receiver: &AnyObject, selector: Sel) -> Self {
        let method = receiver.class().instance_method(selector).unwrap();
        let stub = TransferSystem::class().instance_method(selector).unwrap();
        assert_eq!(method.arguments_count(), stub.arguments_count());
        assert_eq!(&*method.return_type(), &*stub.return_type());
        for i in 0..method.arguments_count() {
            assert_eq!(
                method.argument_type(i).as_deref(),
                stub.argument_type(i).as_deref()
            );
        }
        // SAFETY: The two selectors match their AppKit signatures and access
        // no receiver state. The fixture owns this scope on the main thread.
        Self(method, unsafe {
            method.set_implementation(stub.implementation())
        })
    }
}

impl Drop for Substitute {
    fn drop(&mut self) {
        // SAFETY: Restore the same method, including when a check fails.
        unsafe { self.0.set_implementation(self.1) };
    }
}

pub(super) fn exercise(h: &mut Harness, root: &Path) -> anyhow::Result<()> {
    assert!(MainThreadMarker::new().is_some());
    assert_eq!(
        std::env::var("MILKTOWN_TEST_CLIPBOARD").as_deref(),
        Ok("isolated")
    );
    let home = milktown::storage::root().canonicalize()?;
    assert_eq!(
        home.parent(),
        Some(std::env::temp_dir().canonicalize()?.as_path())
    );
    assert_eq!(root, home.join("图片传输"));
    let source = root.join("回收.png");
    let bytes = fs::read(root.join("回声.png"))?;
    fs::write(&source, &bytes)?;
    let input = "![测试](回收.png)";
    replace(h, input);
    // SAFETY: NSWorkspace and NSFileManager both return their singleton.
    let workspace: Retained<AnyObject> = unsafe { msg_send![class!(NSWorkspace), sharedWorkspace] };
    let manager: Retained<AnyObject> = unsafe { msg_send![class!(NSFileManager), defaultManager] };
    {
        let _lookup = Substitute::install(&workspace, sel!(URLForApplicationWithBundleIdentifier:));
        h.act("set:imageService:iPic");
        mac::clipboard("保留", None);
        h.act("upload-one");
        mac::call("pump", json!({"seconds":0.01}));
        h.cx.advance_clock(Duration::from_millis(120));
        h.draw();
        assert_eq!(notice(h), "iPic is not installed");
        assert_eq!(h.source(), input);
        assert_eq!(mac::call("paste", json!({}))["text"], "保留");
        h.act("set:imageService:Custom");
        h.pass("missing_ipic_preserves_the_source_and_clipboard_after_async_app_lookup");

        let mut other = Harness::new();
        other.act("set:locale:English");
        other.act("set:imageService:iPic");
        other.text(&format!("![关窗]({})", source.display()));
        other.act("upload-one");
        assert_eq!(notice(&mut other), "Uploading…");
        other.apply(|_, w, _| w.remove_window());
        other.cx.run_until_parked();
        mac::call("pump", json!({"seconds":0.01}));
        other.cx.advance_clock(Duration::from_millis(120));
        other.cx.run_until_parked();
        assert!(other.cx.update(|cx| cx.windows().is_empty()));
        assert_eq!(h.source(), input);
        assert_eq!(fs::read(&source)?, bytes);
        assert_eq!(mac::call("paste", json!({}))["text"], "保留");
        h.pass("closing_a_window_during_application_lookup_leaves_other_documents_untouched");
    }
    {
        let _trash = Substitute::install(&manager, sel!(trashItemAtURL:resultingItemURL:error:));
        h.act("image-trash");
        h.key("enter");
        assert_eq!(notice(h), "Could not move item to Trash");
        assert_eq!(h.source(), input);
        assert_eq!(fs::read(&source)?, bytes);
        let trash = root.join("模拟回收");
        fs::create_dir(&trash)?;
        h.act("image-trash");
        h.key("enter");
        assert!(!source.exists());
        assert_eq!(fs::read(trash.join("回收.png"))?, bytes);
        assert_eq!(h.source(), "");
        h.pass("image_trash_removes_the_markdown_reference_only_after_the_system_reports_success");
        sidebar_trash(h, root)?;
    }
    Ok(())
}

fn sidebar_trash(parent: &mut Harness, root: &Path) -> anyhow::Result<()> {
    let folder = root.join("侧栏");
    fs::create_dir(&folder)?;
    let note = folder.join("草稿.md");
    let target = root.join("模拟回收/草稿.md");
    fs::write(&note, "on disk")?;
    fs::write(&target, "already there")?;
    let mut h = Harness::new();
    h.act("set:locale:English");
    h.act("set:autoSave:false");
    pick(&mut h, "open", &[&note]);
    h.key("cmd-down");
    h.text(" + unsaved");
    let trash = |h: &mut Harness| {
        h.key("cmd-ctrl-3");
        h.key("home");
        assert!(!h.apply(|ed, _, _| ed.disabled("copy-path")));
        h.act("copy-path");
        assert_eq!(mac::call("paste", json!({}))["text"], json!(note));
        h.act("erase-start");
        h.apply(|ed, _, _| assert_eq!(ed.active_dialog().map(|d| d.0), Some("side-trash")));
        h.key("enter");
    };
    trash(&mut h);
    assert_eq!(notice(&mut h), "Could not move item to Trash");
    assert_eq!(fs::read_to_string(&note)?, "on disk");
    assert_eq!(fs::read_to_string(&target)?, "already there");
    assert_eq!(h.source(), "on disk + unsaved");
    parent.pass("sidebar_trash_failure_keeps_the_dirty_editor_and_both_disk_files");

    fs::remove_file(&target)?;
    trash(&mut h);
    assert!(!note.exists());
    assert_eq!(fs::read_to_string(&target)?, "on disk");
    assert_eq!(h.source(), "on disk + unsaved");
    h.act("side-undo");
    assert!(!target.exists());
    assert_eq!(fs::read_to_string(&note)?, "on disk");
    assert_eq!(h.source(), "on disk + unsaved");
    super::super::files_picker::without_save_panel(&mut h, |h| h.key("cmd-s"));
    assert_eq!(fs::read_to_string(&note)?, "on disk + unsaved");
    parent.pass("undo_sidebar_trash_reconnects_the_dirty_draft_and_only_save_writes_it");
    Ok(())
}
