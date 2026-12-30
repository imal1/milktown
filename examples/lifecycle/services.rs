//! Standalone sandbox process, with only the OS presentation boundaries
//! substituted. Keep the real editor, AppKit responder chain and callbacks.
use super::*;
use objc2::{msg_send, rc::Retained, runtime::AnyClass};
use objc2_foundation::NSString;
use std::ffi::{CString, c_char, c_void};

fn load(dir: &std::path::Path, name: &str) -> anyhow::Result<()> {
    ensure!(std::env::var("MILKTOWN_TEST_CLIPBOARD").as_deref() == Ok("isolated"));
    let root = std::env::current_dir()?;
    ensure!(dir.canonicalize()? == root.join(name));
    ensure!(root.parent() == Some(std::env::temp_dir().canonicalize()?.as_path()));
    let bundle = CString::new(
        root.join("AppKitFixture.bundle")
            .as_os_str()
            .as_encoded_bytes(),
    )?;
    unsafe extern "C" {
        fn dlopen(path: *const c_char, flags: i32) -> *mut c_void;
    }
    // SAFETY: lifecycle.py compiled this test-only bundle in its private
    // temporary directory. Its classes stay loaded until this child exits.
    unsafe {
        ensure!(
            !dlopen(bundle.as_ptr(), 2).is_null(),
            "cannot load test bundle"
        );
    }
    Ok(())
}

pub(super) fn watch_launch(dir: &std::path::Path) -> anyhow::Result<()> {
    load(dir, "startup")?;
    let fixture = AnyClass::get(c"StartupFixture").context("missing startup fixture")?;
    // SAFETY: this installs a timer in this process's main run loop only.
    unsafe {
        let _: () = msg_send![fixture, watchLaunch];
    }
    Ok(())
}

fn install(dir: &std::path::Path) -> anyhow::Result<&'static AnyClass> {
    load(dir, "services")?;
    let fixture = AnyClass::get(c"AppKitFixture").context("missing fixture class")?;
    // SAFETY: all OS stand-ins have matching Objective-C signatures.
    unsafe {
        let installed: bool = msg_send![fixture, install];
        ensure!(installed, "missing system boundary");
        Ok(fixture)
    }
}

pub(super) async fn run(app: &mut AsyncApp, dir: PathBuf) -> anyhow::Result<()> {
    settle(app).await;
    let fixture = install(&dir)?;
    let doc = app
        .update(|cx| windows(cx).pop())
        .context("service window")?;
    let mut passes = Vec::new();
    let mut pass = |name: &'static str| {
        println!("test macos::{name} ... ok");
        passes.push(name);
    };
    let command = |app: &mut AsyncApp, id: &str| doc.update(app, |ed, w, cx| ed.command(id, w, cx));
    let source = |app: &mut AsyncApp| doc.update(app, |ed, _, _| ed.doc.source());
    let start = source(app)?;
    command(app, "select-all")?;
    command(app, "pick-contact:email")?;
    settle(app).await;
    ensure!(
        source(app)? == "writer@example.invalid",
        "selected address did not reach the editor"
    );
    command(app, "undo")?;
    ensure!(source(app)? == start, "contact selection was not undoable");
    pass("appkit_pick_contact_replaces_selection_and_undo_restores_document");

    let appkit =
        objc2_app_kit::NSApplication::sharedApplication(objc2::MainThreadMarker::new().unwrap());
    let id = doc.update(app, |_, w, _| mac::invoke(Some(w), "window", json!({})))?;
    let window = appkit
        .windowWithWindowNumber(id.as_i64().context("window number")? as isize)
        .context("missing document window")?;
    // SAFETY: AppKitFixture runs on the main thread. Its requestor methods
    // use only the responder chain of the specified window and a private board.
    let replace = || -> bool { unsafe { msg_send![fixture, replaceSelection: &*window] } };
    let empty_rejected: bool = unsafe { msg_send![fixture, rejectEmptyDocument] };
    ensure!(empty_rejected && mac::call("services-take", json!({})).is_null());
    pass("appkit_empty_service_request_does_not_create_a_document");
    command(app, "select-all")?;
    settle(app).await;
    command(app, "plain-compare")?;
    settle(app).await;
    ensure!(doc.update(app, |ed, _, _| ed.plain_pages().is_some())?);
    ensure!(
        !replace(),
        "a service could replace the hidden writing selection"
    );
    ensure!(source(app)? == start);
    command(app, "escape")?;
    settle(app).await;
    ensure!(doc.update(app, |ed, _, _| ed.doc.selected())? == start);
    pass("appkit_plain_compare_hides_the_writing_selection_from_system_services");
    ensure!(replace(), "no editable selection");
    settle(app).await;
    ensure!(
        source(app)? == format!("review {start}"),
        "wrong service replacement"
    );
    command(app, "undo")?;
    command(app, "select-all")?;
    settle(app).await;
    ensure!(replace(), "no selection after undo");
    command(app, "top-doc")?;
    settle(app).await;
    ensure!(
        source(app)? == start,
        "late service result followed the cursor"
    );
    pass("appkit_service_replaces_only_original_selection_and_supports_undo");

    let input =
        |app: &mut AsyncApp, text: &str| doc.update(app, |ed, w, cx| ed.commit(None, text, w, cx));
    command(app, "set:textReplacement:true")?;
    command(app, "set:autocorrect:true")?;
    command(app, "select-all")?;
    input(app, "omw")?;
    input(app, " ")?;
    input(app, "teh")?;
    input(app, "!")?;
    ensure!(
        source(app)? == "On my way the!",
        "replacement and correction: {:?}",
        source(app)?
    );
    command(app, "set:textReplacement:false")?;
    command(app, "set:autocorrect:false")?;
    input(app, " omw")?;
    input(app, ".")?;
    ensure!(source(app)? == "On my way the! omw.");
    pass("appkit_user_replacement_and_correction_preserve_typed_delimiters");
    command(app, "select-all")?;
    let passage = "🦆 **wrod**\nThey goes home.";
    input(app, passage)?;
    command(app, "set:grammar:true")?;
    let selected = |app: &mut AsyncApp| doc.update(app, |ed, _, _| ed.doc.selected());
    for (action, expected) in [("top-doc", "wrod"), ("learn", "goes"), ("unlearn", "wrod")] {
        if action == "unlearn" {
            doc.update(app, |ed, w, cx| {
                use gpui::EntityInputHandler;
                ed.set_selected_text_range(6..6, w, cx);
            })?;
        }
        command(app, action)?;
        command(app, "top-doc")?;
        command(app, "check-spelling")?;
        settle(app).await;
        ensure!(
            selected(app)? == expected,
            "expected {expected} after {action}, selected {:?}",
            selected(app)?
        );
    }
    ensure!(source(app)? == passage);
    pass("appkit_check_spelling_selects_the_exact_utf16_grammar_fragment_after_learning_a_word");

    // Only the fixture receives the utterance and the definition request.
    let speech = || -> Retained<NSString> { unsafe { msg_send![fixture, audibleText] } };
    for (action, expected) in [
        ("speak", "wrod"),
        ("pause-speak", ""),
        ("pause-speak", "wrod"),
        ("stop-speak", ""),
    ] {
        command(app, action)?;
        ensure!(
            speech().to_string() == expected,
            "wrong utterance after {action}"
        );
    }
    let lookup: bool = unsafe { msg_send![fixture, lookupSelection: &*window] };
    ensure!(lookup, "no responder for lookup");
    settle(app).await;
    let definition: Retained<NSString> = unsafe { msg_send![fixture, dictionaryText] };
    ensure!(
        selected(app)? == "wrod"
            && definition.to_string() == if window.isKeyWindow() { "wrod" } else { "" },
        "lookup gave {:?} at {:?}",
        definition,
        selected(app)?
    );
    pass("appkit_lookup_and_read_aloud_use_the_selected_text");
    command(app, "top-doc")?;
    command(app, "speak")?;
    ensure!(
        speech().to_string() == "🦆 wrod\nThey goes home.",
        "speech with markup: {:?}",
        speech()
    );
    command(app, "stop-speak")?;
    ensure!(source(app)? == passage);
    pass("appkit_read_aloud_omits_markdown_without_editing");

    let sample = dir.join("sample.png");
    image::RgbaImage::from_pixel(8, 8, image::Rgba([45, 55, 65, 255])).save(&sample)?;
    // A camera service may supply only TIFF. A failed import must release
    // the pending attachment so that a second capture can still succeed.
    let capture = || -> bool { unsafe { msg_send![fixture, importTIFF: &*window] } };
    command(app, "bottom-doc")?;
    settle(app).await;
    let assets = dir.join("Launch.assets");
    fs::write(&assets, "not a directory")?;
    ensure!(capture(), "TIFF not accepted");
    settle(app).await;
    ensure!(source(app)? == passage && fs::read_to_string(&assets)? == "not a directory");
    fs::remove_file(&assets)?;
    ensure!(capture(), "camera unavailable after a failed import");
    settle(app).await;
    let saved = fs::read_dir(&assets)?
        .next()
        .context("no converted capture")??
        .path();
    ensure!(source(app)?.ends_with(&format!(
        "(Launch.assets/{})",
        saved.file_name().unwrap().to_string_lossy()
    )));
    ensure!(
        image::image_dimensions(&saved)? == (8, 8)
            && fs::read(&saved)?.starts_with(b"\x89PNG\r\n\x1a\n")
    );
    command(app, "undo")?;
    ensure!(source(app)? == passage);
    pass("appkit_camera_retries_a_blocked_asset_folder_and_converts_tiff_to_png");

    let photo = "![view](sample.png)";
    command(app, "select-all")?;
    input(app, photo)?;
    command(app, "goto:3")?;
    command(app, "set:imageService:iPic")?;
    mac::clipboard("still private", None);
    // SAFETY: do not issue an upload command unless the lookup, launch and
    // named-board entry points have all been isolated in this child.
    let isolated: bool = unsafe { msg_send![fixture, prepareUpload] };
    ensure!(isolated);
    command(app, "upload-one")?;
    settle(app).await;
    let busy = mac::start(None, "ipic", json!({"paths":[sample]}));
    let version: bool = unsafe { msg_send![fixture, acceptUpload] };
    ensure!(version, "missing iPic version request");
    settle(app).await;
    ensure!(mac::take(busy).context("busy response")?["error"] == "iPic is busy");
    let reply: bool = unsafe { msg_send![fixture, finishUpload] };
    ensure!(reply, "wrong or missing iPic image");
    settle(app).await;
    ensure!(
        source(app)? == "![view](https://example.invalid/picture.png)",
        "iPic source {:?}",
        source(app)?
    );
    command(app, "undo")?;
    ensure!(source(app)? == photo && mac::call("paste", json!({}))["text"] == "still private");
    pass("appkit_ipic_upload_replaces_the_image_once_and_does_not_use_the_editor_clipboard");
    let denied = mac::start(None, "ipic", json!({"paths":[sample]}));
    settle(app).await;
    ensure!(mac::take(denied).context("failed launch")?["error"] == "Uploader refused");
    unsafe {
        let _: () = msg_send![fixture, releasePeer];
    }
    pass("appkit_ipic_launch_failure_reported_after_busy_request");

    fs::write(
        dir.join("services.json"),
        serde_json::to_vec_pretty(&passes)?,
    )?;
    command(app, "close")?;
    command(app, "secondary")?;
    app.update(request_quit);
    Ok(())
}
