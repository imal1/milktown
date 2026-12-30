//! Exercise NSApplication/NSWindow rather than the headless GPUI harness.
//! The test driver requires a disposable MILKTOWN_HOME and never opens user files.
use anyhow::{Context, ensure};
use gpui::{App, AsyncApp, WindowHandle};
use milktown::{
    editor::{Editor, Runtime, Start, initial_path, launch, request_quit, restore_session},
    mac, menus,
    settings::Prefs,
};
use serde_json::json;
use std::{fs, path::PathBuf, time::Duration};

#[path = "lifecycle/input.rs"]
mod native_input;
#[path = "lifecycle/menu.rs"]
mod native_menus;
#[path = "lifecycle/print.rs"]
mod native_print;
#[path = "lifecycle/services.rs"]
mod native_services;
#[path = "lifecycle/startup.rs"]
mod startup;

fn windows(app: &App) -> Vec<WindowHandle<Editor>> {
    app.windows()
        .into_iter()
        .filter_map(|w| w.downcast::<Editor>())
        .collect()
}
async fn settle(app: &AsyncApp) {
    app.background_executor()
        .timer(Duration::from_millis(360))
        .await
}
async fn exercise(app: &mut AsyncApp, dir: PathBuf) -> anyhow::Result<()> {
    let mut passes = vec![];
    let mut pass = |name: &str| {
        println!("test macos::{name} ... ok");
        passes.push(name.to_owned());
    };
    settle(app).await;
    let doc = app
        .update(|cx| windows(cx).pop())
        .context("no editor window")?;
    let title = doc.update(app, |_, w, _| w.window_title())?;
    ensure!(title == "Launch.md", "window title {title}");
    ensure!(
        doc.update(app, |_, w, _| mac::invoke(
            Some(w),
            "services-share",
            json!({"path":dir.join("Launch.md")})
        ))? == true,
        "couldn't create sharing picker"
    );
    pass("appkit_share_creates_picker_without_transmitting");
    app.update(|cx| native_menus::probe(cx, &dir))?;
    pass("appkit_english_chinese_menu_tree_shortcuts_and_command_states");
    pass("appkit_open_recent_and_menu_tags_stable_for_100_state_changes");
    pass("appkit_custom_export_menu_add_rename_reorder_remove_and_restore");
    let registered = mac::call("services-registered", json!({}));
    ensure!(
        registered == true,
        "Services menu not connected to AppKit {registered}"
    );
    pass("appkit_services_submenu_is_registered_with_application");
    ensure!(
        mac::call("services-context-test", json!({})) == json!(["Search › 查词"]),
        "context actions include hidden, disabled or replaced entries"
    );
    doc.update(app, |ed, w, cx| ed.command("select-all", w, cx))?;
    settle(app).await;
    let generation = doc.update(app, |_, w, _| {
        mac::invoke(Some(w), "services-selection-test", json!({}))
    })?;
    ensure!(
        generation.is_number(),
        "selection did not reach the services responder"
    );
    // The document window, selection generation and editability determine
    // availability. The isolated clipboard suppresses third-party providers.
    let options = |w: &gpui::Window, device: bool| {
        mac::invoke(
            Some(w),
            "services-options",
            json!({"generation":generation,"device":device}),
        )
    };
    for device in [false, true] {
        ensure!(
            doc.update(app, |_, w, _| options(w, device))? == json!([]),
            "missing service context"
        );
    }
    let try_share =
        |w: &gpui::Window| mac::invoke(Some(w), "services-share", json!({"generation":generation}));
    ensure!(
        doc.update(app, |_, w, _| try_share(w))? == true,
        "missing text share picker"
    );
    // No providers are installed in this isolated process. An unavailable
    // service or a dismissed sharing picker must preserve the selected text.
    let selected = doc.update(app, |ed, _, _| ed.doc.selected())?;
    for action in [
        "share-selection".to_owned(),
        format!("run-service:{generation}:0"),
        format!("run-service:device:{generation}:0"),
    ] {
        doc.update(app, |ed, w, cx| ed.command(&action, w, cx))?;
        ensure!(
            doc.update(app, |ed, _, _| ed.doc.selected())? == selected,
            "unavailable {action} lost the selection"
        );
    }
    doc.update(app, |ed, w, cx| ed.command("top-doc", w, cx))?;
    settle(app).await;
    ensure!(
        doc.update(app, |_, w, _| try_share(w))? == false,
        "stale text reached share picker"
    );
    for device in [false, true] {
        ensure!(
            doc.update(app, |_, w, _| options(w, device))?.is_null(),
            "stale service context"
        );
    }
    doc.update(app, |ed, w, cx| {
        ed.command(&format!("run-service:{generation}:0"), w, cx);
        ed.command("share-selection", w, cx);
    })?;
    ensure!(
        doc.update(app, |ed, _, _| ed.doc.selected().is_empty()
            && ed.doc.source() == selected)?,
        "stale service request changed the document"
    );
    pass("appkit_context_services_and_devices_reject_stale_generations");
    pass("appkit_selection_context_service_validation_and_share_without_transmitting");
    let start = doc.update(app, |ed, _, _| {
        ed.doc.to(2, false);
        ed.doc.source()
    })?;
    // A locked desktop has no NSApp.mainWindow. GPUI routes a menu
    // command to the application in that case. Explicitly bind the test
    // window to receive the real command in the isolated harness.
    let fallback = app.update(|cx| {
        if cx.active_window().is_some() {
            return false;
        }
        cx.on_action::<menus::Command>(move |command, cx| {
            if command.0 == "h2" && cx.active_window().is_none() {
                let _ = doc.update(cx, |_, w, cx| {
                    w.dispatch_action(Box::new(command.clone()), cx)
                });
            }
        });
        true
    });
    native_menus::invoke_heading()?;
    settle(app).await;
    let result = doc.update(app, |ed, _, _| ed.doc.source())?;
    ensure!(
        result == format!("#{start}"),
        "NSMenu heading dispatch {result:?}"
    );
    doc.update(app, |ed, w, cx| ed.command("undo", w, cx))?;
    ensure!(
        doc.update(app, |ed, _, _| ed.doc.source())? == start,
        "undo NSMenu heading"
    );
    pass(if fallback {
        "appkit_perform_menu_action_registered_test_window"
    } else {
        "appkit_perform_menu_action_main_window"
    });
    native_input::probe(app, doc).await?;
    pass("appkit_nstextinputclient_marked_range_selection_candidate_rect_and_undo");
    pass("appkit_nsstring_attributed_text_reconversion_emoji_and_readonly");
    pass("appkit_plain_compare_rejects_ime_composition_and_commit_then_restores_selection");
    native_print::cancel(app, doc, true).await?;
    pass("appkit_document_page_setup_sheet_open_and_cancel");
    native_print::cancel(app, doc, false).await?;
    pass("appkit_paginated_pdf_print_panel_open_and_cancel");
    let versions = mac::call("versions", json!({"path":dir.join("Launch.md")}));
    ensure!(
        versions.as_array().is_some_and(|v| !v.is_empty()),
        "no historic copy returned by the volume"
    );
    ensure!(
        mac::version_bytes(
            &dir.join("Launch.md"),
            std::path::Path::new(versions[0]["path"].as_str().unwrap()),
            versions[0]["token"].as_u64().unwrap()
        )
        .as_deref()
            == Some("# 最初草稿".as_bytes()),
        "unexpected historical contents"
    );
    doc.update(app, |ed, w, cx| {
        ed.command("history", w, cx);
        ed.command("secondary", w, cx)
    })?;
    settle(app).await;
    let copy = app
        .update(|cx| {
            windows(cx)
                .into_iter()
                .find(|h| h.window_id() != doc.window_id())
        })
        .context("missing copy window")?;
    ensure!(
        copy.update(app, |ed, _, _| ed.file.path.is_none()
            && ed.doc.dirty()
            && ed.doc.source() == "# 最初草稿")?,
        "history copy aliasing the original"
    );
    copy.update(app, |ed, w, cx| {
        ed.command("close", w, cx);
        ed.command("secondary", w, cx)
    })?;
    settle(app).await;
    ensure!(
        app.update(|cx| windows(cx).len()) == 1,
        "copy was not closed"
    );
    pass("appkit_version_copy_opens_unsaved_independent_document");

    let disk = dir.join("Launch.md");
    fs::write(&disk, [0, 0, 255, 0])?;
    for _ in 0..6 {
        settle(app).await;
        if doc.update(app, |ed, _, _| ed.file.conflict)? {
            break;
        }
    }
    ensure!(
        doc.update(app, |ed, _, _| ed.file.conflict
            && ed.file.external()
            && ed.doc.source() == start)?,
        "failed disk reload lost content or signalled success"
    );
    fs::write(&disk, &start)?;
    doc.update(app, |ed, w, cx| ed.command("accept", w, cx))?;
    ensure!(
        doc.update(app, |ed, _, _| !ed.file.conflict
            && !ed.file.external()
            && ed.doc.source() == start)?,
        "failed to recover from external invalid encoding"
    );
    pass("appkit_monitor_invalid_disk_reload_protects_content_and_retries");
    let picture = dir.join("sample.png");
    image::RgbaImage::from_pixel(8, 8, image::Rgba([30, 40, 50, 255])).save(&picture)?;
    let assets = dir.join("Launch.assets");
    let camera = |w: &gpui::Window, kind: &str| {
        mac::invoke(
            Some(w),
            "services-camera-test",
            json!({"type":kind,"path":picture}),
        ) == true
    };
    doc.update(app, |ed, w, cx| ed.command("bottom-doc", w, cx))?;
    settle(app).await;
    let before = doc.update(app, |ed, _, _| ed.doc.source())?;
    ensure!(
        doc.update(app, |_, w, _| camera(w, "public.png"))?,
        "responder chain refused camera image"
    );
    settle(app).await;
    let linked = doc.update(app, |ed, _, _| ed.doc.source())?;
    ensure!(
        linked.starts_with(&format!("{before}![image-")) && linked.contains("Launch.assets/"),
        "wrong image position {linked}"
    );
    let saved = fs::read_dir(&assets)?
        .next()
        .context("no attachment")??
        .path();
    ensure!(
        fs::read(saved)? == fs::read(&picture)?,
        "camera bytes changed"
    );
    doc.update(app, |ed, w, cx| ed.command("undo", w, cx))?;
    ensure!(
        doc.update(app, |ed, _, _| ed.doc.source())? == before,
        "camera undo"
    );
    pass("appkit_camera_retains_image_and_inserts_at_caret");
    settle(app).await;
    ensure!(
        doc.update(app, |_, w, _| camera(w, "com.adobe.pdf"))?,
        "scan rejected"
    );
    settle(app).await;
    let linked = doc.update(app, |ed, _, _| ed.doc.source())?;
    ensure!(
        linked.starts_with(&format!("{before}[scan-")) && linked.ends_with(".pdf)"),
        "scan must stay a PDF {linked}"
    );
    let pdf = fs::read_dir(&assets)?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|s| s == "pdf"))
        .context("missing PDF")?;
    ensure!(fs::read(pdf)?.starts_with(b"%PDF-"), "invalid scan");
    doc.update(app, |ed, w, cx| ed.command("undo", w, cx))?;
    pass("appkit_camera_preserves_scanned_pdf");
    settle(app).await;
    doc.update(app, |ed, w, cx| {
        assert!(camera(w, "public.png"));
        ed.command("top-doc", w, cx)
    })?;
    settle(app).await;
    ensure!(
        doc.update(app, |ed, _, _| ed.doc.source())? == before
            && fs::read_dir(&assets)?.count() == 2,
        "stale camera result applied"
    );
    doc.update(app, |ed, w, cx| ed.command("readonly", w, cx))?;
    settle(app).await;
    ensure!(
        !doc.update(app, |_, w, _| camera(w, "public.png"))?,
        "read-only window accepted a camera import"
    );
    doc.update(app, |ed, w, cx| ed.command("readonly", w, cx))?;
    pass("appkit_camera_rejects_stale_position_and_readonly");
    let touch = |w: &gpui::Window, action: &str| {
        mac::invoke(Some(w), "services-touch-test", json!({"action":action}))
    };
    let layout = doc.update(app, |ed, w, cx| {
        ed.doc.select(before.len() - 4..before.len());
        ed.tick(w, cx);
        touch(w, "bold")
    })?;
    ensure!(
        layout == "text",
        "failed to construct text touch bar {layout}"
    );
    settle(app).await;
    ensure!(
        doc.update(app, |ed, _, _| ed.doc.source())?
            .ends_with("first **line**"),
        "touch bar did not format selection"
    );
    doc.update(app, |ed, w, cx| ed.command("undo", w, cx))?;
    pass("touch_bar_constructs_group_and_edits_selection");
    for (fixture, expected) in [
        ("\n\n> 引用", "text"),
        ("\n\n- 配料", "list"),
        ("\n\n```rs\nlet n=4;\n```", "code"),
        ("\n\n| A | B |\n|---|---|\n| 1 | 2 |", "table"),
        ("\n\n$$\nx^2\n$$", "math"),
    ] {
        let layout = doc.update(app, |ed, w, cx| {
            ed.command("bottom-doc", w, cx);
            ed.commit(None, fixture, w, cx);
            ed.tick(w, cx);
            touch(w, "")
        })?;
        ensure!(layout == expected, "{expected} bar unavailable {layout}");
        doc.update(app, |ed, w, cx| ed.command("undo", w, cx))?;
    }
    ensure!(
        doc.update(app, |ed, _, _| ed.doc.source())? == before,
        "touch actions changed original"
    );
    pass("touch_bar_list_code_table_and_math_layouts");
    doc.update(app, |ed, w, cx| ed.command("new-tab", w, cx))?;
    settle(app).await;
    let other = app
        .update(|cx| {
            windows(cx)
                .into_iter()
                .find(|h| h.window_id() != doc.window_id())
        })
        .context("no tab")?;
    let count = other.update(app, |_, w, _| w.tabbed_windows().unwrap_or_default().len())?;
    ensure!(
        count == 2,
        "expected two grouped AppKit windows, got {count}"
    );
    pass("native_title_and_tabs");
    let root = dir.join("Letters");
    let note = root.join("A/封面.md");
    fs::create_dir_all(root.join("A"))?;
    fs::write(&note, "First")?;
    fs::write(root.join("Z.md"), "Last")?;
    other.update(app, |ed, w, cx| {
        ed.command(&format!("open:{}", root.display()), w, cx);
        for id in ["files", "home", "right", "right", "enter"] {
            ed.command(id, w, cx)
        }
    })?;
    for _ in 0..5 {
        settle(app).await;
        if other.update(app, |ed, _, _| ed.file.path.is_some())? {
            break;
        }
    }
    ensure!(
        other.update(app, |ed, _, _| ed.doc.source())? == "First",
        "file tree lost a key while waiting for directory contents"
    );
    other.update(app, |ed, w, cx| {
        for id in ["files", "end", "enter", "escape"] {
            ed.command(id, w, cx)
        }
    })?;
    settle(app).await;
    ensure!(
        other.update(app, |ed, _, _| ed.doc.source())? == "First",
        "cancelled file selection opened after focus returned to editor"
    );
    pass("asynchronous_tree_expansion_keeps_keyboard_order_and_respects_escape");
    other.update(app, |ed, w, cx| ed.command("close", w, cx))?;
    settle(app).await;
    app.update(|cx| launch(cx, Start::Path(dir.join("Launch.md")), 0));
    ensure!(
        app.update(|cx| windows(cx).len()) == 1,
        "document opened twice"
    );
    pass("open_file_deduplicates");
    let base = dir.canonicalize()?;
    let old = base.join("Drafts");
    let new = base.join("Outlines");
    fs::create_dir(&old)?;
    let another = old.join("东京.md");
    fs::write(&another, "# 日记")?;
    app.update(|cx| launch(cx, Start::Path(another.clone()), 0));
    settle(app).await;
    let draft = app
        .update(|cx| {
            windows(cx)
                .into_iter()
                .find(|h| h.window_id() != doc.window_id())
        })
        .context("draft needed")?;
    draft.update(app, |ed, w, cx| {
        ed.command("bottom-doc", w, cx);
        ed.command("enter", w, cx);
    })?;
    doc.update(app, |ed, w, cx| {
        ed.command(&format!("open:{}", another.display()), w, cx)
    })?;
    settle(app).await;
    ensure!(
        doc.update(app, |ed, _, _| ed.file.path == Some(base.join("Launch.md")))?,
        "reopened a dirty file in a second editor"
    );
    ensure!(draft.update(app, |ed, _, _| ed.doc.dirty())?);
    pass("sidebar_open_activates_existing_document");
    draft.update(app, |ed, w, cx| {
        use gpui::EntityInputHandler;
        ed.replace_text_in_range(None, "未保存的窗外雨", w, cx);
    })?;
    doc.update(app, |ed, w, cx| {
        use gpui::EntityInputHandler;
        ed.command("search", w, cx);
        ed.replace_text_in_range(None, "Launch", w, cx);
    })?;
    settle(app).await;
    doc.update(app, |ed, w, cx| {
        use gpui::EntityInputHandler;
        ed.command("select-all", w, cx);
        ed.replace_text_in_range(None, "窗外雨", w, cx);
        ed.command("enter", w, cx);
    })?;
    settle(app).await;
    settle(app).await;
    ensure!(
        draft.update(app, |ed, _, _| ed.doc.cursor()
            == ed.doc.source().find("窗外雨").unwrap())?,
        "pending Enter did not use the latest search and live text in the other window"
    );
    doc.update(app, |ed, w, cx| ed.command("sidebar", w, cx))?;
    pass("asynchronous_folder_search_uses_latest_query_and_other_window_draft");
    doc.update(app, |ed, w, cx| ed.relocate(&old, &new, w, cx))?;
    settle(app).await;
    let moved = new.join("东京.md");
    ensure!(
        draft.update(app, |ed, _, _| ed.file.path.as_ref() == Some(&moved)
            && !ed.file.external()
            && ed.doc.dirty())?,
        "directory move lost track of open editor"
    );
    let original = draft.update(app, |ed, _, _| ed.doc.source())?;
    let recovery = draft.update(app, |ed, _, _| ed.file.recovery.clone())?;
    let record: milktown::storage::Recovery =
        milktown::storage::read_json(&recovery).context("checkpoint")?;
    ensure!(record.path.as_ref() == Some(&moved) && record.text == original);
    draft.update(app, |ed, w, cx| {
        ed.command("save", w, cx);
        ed.command("close", w, cx)
    })?;
    settle(app).await;
    ensure!(
        !old.exists()
            && fs::read_to_string(&moved)? == original
            && app.update(|cx| windows(cx).len()) == 1
    );
    pass("moving_folder_updates_other_window_and_recovery");
    doc.update(app, |ed, w, cx| ed.command("settings-images", w, cx))?;
    settle(app).await;
    let settings = app
        .update(|cx| {
            windows(cx)
                .into_iter()
                .find(|h| h.window_id() != doc.window_id())
        })
        .context("no preferences")?;
    app.update(|cx| launch(cx, Start::SettingsAt(4), 0));
    ensure!(
        app.update(|cx| windows(cx).len()) == 2,
        "preferences opened twice"
    );
    settings.update(app, |ed, w, cx| ed.command("set:zoom:125", w, cx))?;
    settle(app).await;
    ensure!(
        doc.update(app, |ed, _, _| ed.modes.zoom)? == 1.25,
        "preference did not reach editor"
    );
    pass("settings_reuse_and_cross_window_refresh");
    app.update(|cx| launch(cx, Start::Blank, 0));
    settle(app).await;
    let scratch = app
        .update(|cx| {
            windows(cx)
                .into_iter()
                .find(|h| h.window_id() != doc.window_id() && h.window_id() != settings.window_id())
        })
        .context("syntax test window")?;
    let input = r"文稿 \(a_1\)  https://example.org";
    let selection = scratch.update(app, |ed, w, cx| {
        use gpui::EntityInputHandler;
        ed.replace_text_in_range(None, input, w, cx);
        ed.doc.to(0, true);
        ed.doc.sel
    })?;
    settings.update(app, |ed, w, cx| {
        ed.command("set:latexDelimiters:true", w, cx);
        ed.command("set:autoLinks:false", w, cx);
    })?;
    settle(app).await;
    let latex = |ed: &Editor| {
        ed.doc.index.lines[0]
            .marks
            .iter()
            .any(|m| m.flags == milktown::markdown::MATH)
    };
    ensure!(
        scratch.update(app, |ed, _, _| !latex(ed) && ed.prefs.on("autoLinks"))?,
        "premature syntax update"
    );
    doc.update(app, |ed, w, cx| ed.command("syntax:dismiss", w, cx))?;
    scratch.update(app, |ed, w, cx| ed.command("toolbar", w, cx))?;
    settle(app).await;
    ensure!(
        app.update(|app| {
            let p = &app.global::<Runtime>().prefs;
            !p.on("autoLinks") && p.on("latexDelimiters")
        }),
        "other preference write discarded pending syntax"
    );
    ensure!(Prefs::load(false).on("latexDelimiters"));
    scratch.update(app, |ed, w, cx| ed.command("syntax:apply", w, cx))?;
    ensure!(scratch.update(app, |ed, _, _| latex(ed)
        && ed.doc.dirty()
        && ed.doc.sel == selection
        && ed.doc.source() == input
        && !ed.prefs.on("autoLinks"))?);
    ensure!(doc.update(app, |ed, _, _| !ed.prefs.on("latexDelimiters")
        && ed.prefs.on("autoLinks"))?);
    pass("multiwindow_markdown_reload_preserves_draft_selection_and_other_preferences");
    scratch.update(app, |ed, w, cx| {
        ed.command("undo", w, cx);
        ed.command("toolbar", w, cx);
    })?;
    ensure!(scratch.update(app, |ed, _, _| ed.doc.is_empty() && !ed.doc.dirty())?);
    settings.update(app, |ed, w, cx| {
        ed.command("set:latexDelimiters:false", w, cx);
        ed.command("set:autoLinks:true", w, cx);
    })?;
    settle(app).await;
    scratch.update(app, |ed, w, cx| ed.command("close", w, cx))?;
    pass("undo_after_syntax_reload_restores_pristine_document");
    settings.update(app, |ed, w, cx| ed.command("close", w, cx))?;
    settle(app).await;
    let second = base.join("second.md");
    fs::write(
        &second,
        "# 第二份\n\n".to_owned() + &"笔记 🍃\n\n".repeat(120),
    )?;
    app.update(|cx| {
        launch(cx, Start::Path(second.clone()), 0);
        launch(cx, Start::Path(second.clone()), 0);
    });
    settle(app).await;
    ensure!(
        app.update(|cx| windows(cx).len()) == 2,
        "duplicate in-flight launch"
    );
    pass("deduplicate_simultaneous_open_events");
    let clean = app
        .update(|cx| {
            windows(cx)
                .into_iter()
                .find(|h| h.window_id() != doc.window_id())
        })
        .context("no clean window")?;
    doc.update(app, |ed, w, cx| {
        ed.command("bottom-doc", w, cx);
        ed.command("enter", w, cx)
    })?;
    settle(app).await;
    ensure!(
        doc.update(app, |ed, _, _| ed.doc.dirty())?,
        "test document not dirty"
    );
    // Use NSApplication's terminate: directly as a Dock quit would.
    app.update(|app| app.quit());
    settle(app).await;
    ensure!(
        mac::call("services-quit", json!({})) == true,
        "termination did not defer"
    );
    app.update(request_quit);
    settle(app).await;
    doc.update(app, |ed, w, cx| ed.command("escape", w, cx))?;
    ensure!(
        !app.update(|cx| cx.global::<Runtime>().quitting),
        "cancel did not reset quit"
    );
    ensure!(
        doc.update(app, |ed, _, _| ed.doc.dirty())?,
        "cancel discarded document"
    );
    ensure!(
        app.update(|cx| windows(cx).len()) == 2,
        "cancel closed a clean document"
    );
    pass("system_quit_can_be_cancelled");
    clean.update(app, |ed, w, cx| ed.command("close", w, cx))?;
    settle(app).await;
    doc.update(app, |ed, w, cx| ed.command("close", w, cx))?;
    doc.update(app, |ed, w, cx| ed.command("accept", w, cx))?;
    settle(app).await;
    ensure!(
        fs::read_to_string(dir.join("Launch.md"))? == "# 纸鸢\n\nfirst line\n\n",
        "save on close failed"
    );
    ensure!(
        app.update(|cx| windows(cx).is_empty()),
        "window remained open"
    );
    pass("save_before_close");
    app.update(|cx| native_menus::verify_idle(&cx.global::<Runtime>().prefs))?;
    pass("appkit_last_document_closes_and_global_commands_remain_available");
    app.update(|cx| launch(cx, Start::Path(dir.join("Launch.md")), 0));
    settle(app).await;
    let first = app
        .update(|cx| windows(cx).pop())
        .context("reopen Launch")?;
    let parent = first.update(app, |ed, w, cx| {
        ed.command("set:launch:Restore", w, cx);
        ed.command("goto:2", w, cx);
        mac::invoke(Some(w), "window", json!({})).as_i64().unwrap()
    })?;
    app.update(|cx| launch(cx, Start::Path(second), parent));
    settle(app).await;
    let last = app
        .update(|cx| {
            windows(cx)
                .into_iter()
                .find(|h| h.window_id() != first.window_id())
        })
        .context("second tab")?;
    last.update(app, |ed, w, cx| {
        ed.command("source", w, cx);
        ed.command("bottom-doc", w, cx);
        ed.command("extend-left", w, cx);
    })?;
    first.update(app, |ed, w, cx| {
        ed.commit(None, "unsaved discard test", w, cx)
    })?;
    settle(app).await;
    ensure!(first.update(app, |ed, _, _| ed.doc.dirty())?);
    fs::write(
        dir.join("lifecycle.json"),
        serde_json::to_vec_pretty(&passes)?,
    )?;
    app.update(request_quit);
    settle(app).await;
    first.update(app, |ed, w, cx| ed.command("secondary", w, cx))?;
    Ok(())
}

async fn verify_restore(app: &mut AsyncApp, dir: PathBuf) -> anyhow::Result<()> {
    settle(app).await;
    settle(app).await;
    let list = app.update(|cx| windows(cx));
    ensure!(list.len() == 2, "restored {} windows", list.len());
    let mut checks: Vec<String> = milktown::storage::read_json(&dir.join("lifecycle.json"))
        .context("no lifecycle records")?;
    let heading_window = list
        .iter()
        .copied()
        .find(|h| {
            h.update(app, |ed, _, _| {
                ed.file
                    .path
                    .as_deref()
                    .is_some_and(|p| p.ends_with("Launch.md"))
            })
            .unwrap_or(false)
        })
        .context("missing shortcut test document")?;
    for h in list {
        h.update(app, |ed, w, _| -> anyhow::Result<()> {
            ensure!(
                w.tabbed_windows().unwrap_or_default().len() == 2,
                "tab group missing"
            );
            if ed
                .file
                .path
                .as_deref()
                .is_some_and(|p| p.ends_with("second.md"))
            {
                ensure!(ed.modes.source, "source mode");
                ensure!(
                    ed.doc.sel.head < ed.doc.sel.anchor && ed.doc.sel.anchor == ed.doc.len(),
                    "selection"
                );
                ensure!(ed.page.height > 900., "layout");
            } else {
                ensure!(
                    ed.doc.source() == "# 纸鸢\n\nfirst line\n\n",
                    "discarded text restored"
                );
            }
            Ok(())
        })??;
    }
    ensure!(
        milktown::storage::recoveries().is_empty(),
        "discard resurrected recovery"
    );
    checks.push("discard_does_not_restore_unsaved_text".into());
    checks.push("relaunch_restores_tabs_mode_and_reverse_selection".into());
    native_menus::verify_user_shortcuts(app, heading_window)?;
    checks.push("appkit_user_key_equivalents_replace_defaults_and_bind_unassigned_commands".into());
    let mut prefs = Prefs::default();
    prefs.set("launch", "Custom");
    prefs.set("launchFolder", dir.to_string_lossy());
    ensure!(initial_path(&prefs) == Some(dir.clone()));
    prefs.set("launch", "Recent");
    prefs.set("recent", false);
    ensure!(initial_path(&prefs).is_none());
    milktown::storage::clear_recent(false)?;
    ensure!(
        !app.update(|cx| restore_session(cx, Default::default())),
        "window history survived clear"
    );
    checks.push("launch_directory_and_clear_history".into());
    app.update(milktown::editor::save_session)?;
    let restored = app.update(|cx| windows(cx));
    for (i, doc) in restored.into_iter().enumerate() {
        doc.update(app, |ed, w, cx| ed.command("close", w, cx))?;
        settle(app).await;
        let recorded: Vec<serde_json::Value> =
            milktown::storage::read_json(&dir.join("Session.json"))
                .context("session after close")?;
        ensure!(
            recorded.len() == 1 - i,
            "stale history after explicit close {recorded:?}"
        );
    }
    ensure!(
        !app.update(|cx| restore_session(cx, Default::default())),
        "last closed window reappeared"
    );
    checks.push("explicit_close_updates_restorable_session_including_last_window".into());
    // Force a real reopen after the zero-window state, then let the close
    // preference be the only reason the second process terminates.
    app.update(|cx| {
        let prefs = &mut cx.global_mut::<Runtime>().prefs;
        prefs.set("recent", false);
        prefs.set("quitLast", true);
        launch(cx, Start::Blank, 0);
        launch(cx, Start::Settings, 0);
    });
    settle(app).await;
    let mut pair = app.update(|cx| windows(cx));
    ensure!(
        pair.len() == 2,
        "missing reopened document or settings window"
    );
    pair.remove(0)
        .update(app, |ed, w, cx| ed.command("close", w, cx))?;
    settle(app).await;
    ensure!(app.update(|cx| cx.windows().len() == 1 && !cx.global::<Runtime>().quitting));
    checks.push("quit_on_last_window_waits_for_final_window".into());
    app.update(|cx| {
        cx.on_app_quit(move |cx| {
            assert!(cx.global::<Runtime>().quitting);
            checks.push("quit_after_final_explicit_window_close".into());
            fs::write(
                dir.join("lifecycle.json"),
                serde_json::to_vec_pretty(&checks).unwrap(),
            )
            .unwrap();
            async {}
        })
        .detach()
    });
    pair[0].update(app, |ed, w, cx| ed.command("close", w, cx))?;
    Ok(())
}
fn main() -> anyhow::Result<()> {
    let dir =
        PathBuf::from(std::env::var_os("MILKTOWN_HOME").context("pass a fresh MILKTOWN_HOME")?);
    if std::env::var_os("MILKTOWN_TEST_STARTUP").is_some() {
        native_services::watch_launch(&dir)?;
        startup::run();
        return Ok(());
    }
    let restore = std::env::var_os("MILKTOWN_TEST_RELAUNCH").is_some();
    let services = std::env::var_os("MILKTOWN_TEST_SERVICES").is_some();
    if !restore {
        fs::create_dir(&dir)?;
        fs::write(dir.join("Launch.md"), "# 最初草稿")?;
    } else {
        ensure!(
            dir.join("lifecycle.json").exists() && dir.join("Session.json").exists(),
            "No first run in disposable home"
        );
    }
    gpui_platform::application().run(move |cx| {
        let mut prefs = Prefs::load(false);
        prefs.set("online", false);
        prefs.set("autoSave", false);
        if services {
            prefs.set("autoUpdate", false);
            prefs.set("spell", false);
            prefs.set("recent", false);
        }
        cx.set_global(Runtime::new(prefs.clone(), false));
        milktown::editor::track_closed_windows(cx);
        mac::call("services-install", json!({}));
        menus::keys(cx);
        menus::idle(cx, &prefs);
        if services {
            launch(cx, Start::Path(dir.join("Launch.md")), 0);
        } else if restore {
            assert!(restore_session(cx, Default::default()))
        } else {
            assert_eq!(
                mac::call("version", json!({"path":dir.join("Launch.md")})),
                true,
                "snapshot temporary document"
            );
            fs::write(dir.join("Launch.md"), "# 纸鸢\n\nfirst line").unwrap();
            launch(cx, Start::Path(dir.join("Launch.md")), 0);
        }
        cx.activate(true);
        cx.spawn(async move |app| {
            let outcome = if services {
                native_services::run(app, dir).await
            } else if restore {
                verify_restore(app, dir).await
            } else {
                exercise(app, dir).await
            };
            if let Err(err) = outcome {
                eprintln!("lifecycle error {err:?}");
                std::process::exit(1)
            }
        })
        .detach()
    });
    Ok(())
}
