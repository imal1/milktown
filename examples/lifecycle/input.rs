//! Drive NSTextInputClient on our own live GPUI NSView. No synthetic system
//! key events and no changes to the user's current input method or clipboard.
use super::*;
use objc2::{msg_send, rc::Retained, runtime::AnyObject};
use objc2_foundation::{NSAttributedString, NSRange, NSRect, NSString};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

const ABSENT: NSRange = NSRange::new(isize::MAX as usize, 0);

// SAFETY: the NSView comes from the live, retained AppKit window, which
// gpui-fast-macos registers as an NSTextInputClient. Send the protocol
// messages outside a GPUI update so they can dispatch back into the app.
fn state(view: &AnyObject) -> (bool, NSRange, NSRange) {
    unsafe {
        (
            msg_send![view, hasMarkedText],
            msg_send![view, markedRange],
            msg_send![view, selectedRange],
        )
    }
}

pub(super) async fn probe(app: &mut AsyncApp, doc: WindowHandle<Editor>) -> anyhow::Result<()> {
    let (view, start) = doc.update(app, |ed, w, _| {
        let RawWindowHandle::AppKit(handle) = w.window_handle().unwrap().as_raw() else {
            unreachable!()
        };
        let view =
            unsafe { Retained::<AnyObject>::retain(handle.ns_view.as_ptr().cast()).unwrap() };
        (view, ed.doc.source())
    })?;
    ensure!(start == "# 纸鸢\n\nfirst line", "unexpected input fixture");
    let command = |app: &mut AsyncApp, id: &str| doc.update(app, |ed, w, cx| ed.command(id, w, cx));
    let source = |app: &mut AsyncApp| doc.update(app, |ed, _, _| ed.doc.source());
    let target = NSRange::new(6, 5);
    let spelling = NSString::from_str("zhong'wen");
    let input = NSAttributedString::from_nsstring(&spelling);
    unsafe {
        let _: () = msg_send![&*view, setMarkedText: &*input, selectedRange: NSRange::new(6,3), replacementRange: target];
    }
    ensure!(
        state(&view) == (true, NSRange::new(6, 9), NSRange::new(12, 3)),
        "marked spelling {:?}",
        state(&view)
    );
    ensure!(
        source(app)? == "# 纸鸢\n\nzhong'wen line",
        "explicit replacement"
    );
    let preview = NSString::from_str("中🦀文");
    unsafe {
        let _: () = msg_send![&*view, setMarkedText: &*preview, selectedRange: NSRange::new(1,2), replacementRange: ABSENT];
    }
    ensure!(
        state(&view) == (true, NSRange::new(6, 4), NSRange::new(7, 2)),
        "updated selection {:?}",
        state(&view)
    );
    settle(app).await;
    let mut actual = NSRange::new(7, 2);
    let text: Option<Retained<NSAttributedString>> = unsafe {
        msg_send![&*view, attributedSubstringForProposedRange: actual, actualRange: &mut actual as *mut NSRange]
    };
    ensure!(
        text.context("no substring")?.string().to_string() == "🦀",
        "UTF-16 composed text"
    );
    let rect: NSRect = unsafe {
        msg_send![&*view, firstRectForCharacterRange: actual, actualRange: &mut actual as *mut NSRange]
    };
    ensure!(
        rect.size.width > 1.
            && rect.size.height > 5.
            && rect.origin.x.is_finite()
            && rect.origin.y.is_finite(),
        "candidate rect {rect:?}"
    );
    let chinese = NSAttributedString::from_nsstring(&NSString::from_str("中文🦀"));
    unsafe {
        let _: () = msg_send![&*view, insertText: &*chinese, replacementRange: ABSENT];
    }
    ensure!(
        state(&view) == (false, ABSENT, NSRange::new(10, 0)),
        "after commit {:?}",
        state(&view)
    );
    ensure!(
        source(app)? == "# 纸鸢\n\n中文🦀 line",
        "composition result"
    );
    command(app, "undo")?;
    ensure!(
        source(app)? == start,
        "one undo restores the original document"
    );
    unsafe {
        let _: () = msg_send![&*view, setMarkedText: &*preview, selectedRange: NSRange::new(4,0), replacementRange: target];
        let _: () = msg_send![&*view, unmarkText];
    }
    ensure!(
        !state(&view).0 && source(app)? == "# 纸鸢\n\n中🦀文 line",
        "unmark discarded composition"
    );
    command(app, "undo")?;
    ensure!(source(app)? == start, "undo unmarked text");
    command(app, "readonly")?;
    unsafe {
        let _: () = msg_send![&*view, setMarkedText: &*input, selectedRange: NSRange::new(0,0), replacementRange: target];
        let _: () = msg_send![&*view, insertText: &*preview, replacementRange: target];
    }
    ensure!(
        !state(&view).0 && source(app)? == start,
        "read-only accepted input"
    );
    command(app, "readonly")?;
    let before = state(&view);
    command(app, "plain-compare")?;
    settle(app).await;
    ensure!(doc.update(app, |ed, _, _| ed.plain_pages().is_some())?);
    unsafe {
        let _: () = msg_send![&*view, setMarkedText: &*input, selectedRange: NSRange::new(0,0), replacementRange: target];
        let _: () = msg_send![&*view, insertText: &*chinese, replacementRange: target];
    }
    ensure!(
        !state(&view).0 && source(app)? == start,
        "plain comparison accepted marked or committed text"
    );
    command(app, "escape")?;
    settle(app).await;
    ensure!(
        state(&view) == before && source(app)? == start,
        "writing selection changed after leaving comparison"
    );
    Ok(())
}
