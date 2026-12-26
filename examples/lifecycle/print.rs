//! Only dismiss sheets belonging to the isolated fixture's document window.
//! Passing NSModalResponseCancel never sends a job to a printer.
use super::*;
use objc2::MainThreadMarker;
use objc2_app_kit::NSApplication;
use std::time::Instant;

pub(super) async fn cancel(
    app: &mut AsyncApp,
    doc: WindowHandle<Editor>,
    setup: bool,
) -> anyhow::Result<()> {
    let appkit = NSApplication::sharedApplication(MainThreadMarker::new().unwrap());
    let id = doc.update(app, |_, w, _| mac::invoke(Some(w), "window", json!({})))?;
    let window = appkit
        .windowWithWindowNumber(id.as_i64().context("document window id")? as isize)
        .context("document window disappeared")?;
    ensure!(window.attachedSheet().is_none(), "unexpected modal sheet");
    let token = doc.update(app, |ed, w, _| {
        if setup {
            return mac::start(Some(w), "page-setup", json!({}));
        }
        let args = milktown2::export::make_request(
            &ed.doc.source(),
            &ed.prefs,
            &ed.theme,
            None,
            None,
            "print",
            "Launch.md",
        );
        mac::start(Some(w), "export", args)
    })?;
    let mut cancelled = false;
    let deadline = Instant::now() + Duration::from_secs(7);
    loop {
        app.background_executor()
            .timer(Duration::from_millis(45))
            .await;
        if let Some(result) = mac::take(token) {
            ensure!(
                cancelled && result["ok"] == false,
                "unexpected response {result} (setup={setup})"
            );
            break;
        }
        ensure!(
            Instant::now() < deadline,
            "waiting for AppKit sheet setup={setup} cancelled={cancelled}"
        );
        if !cancelled && let Some(sheet) = window.attachedSheet() {
            ensure!(sheet.isSheet(), "expected a document modal sheet");
            window.endSheet_returnCode(&sheet, 0);
            cancelled = true;
        }
    }
    settle(app).await;
    ensure!(window.attachedSheet().is_none(), "sheet did not dismiss");
    Ok(())
}
