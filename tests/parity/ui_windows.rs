use super::*;
use gpui::Focusable;
use milktown::{editor, storage};
use std::{fs, path::Path};

pub(super) fn open(h: &mut Harness, start: Start) -> anyhow::Result<()> {
    h.win = h.cx.open_window(size(px(960.), px(700.)), |w, app| {
        app.new(|cx| Editor::new(start, w, cx))
    })?;
    h.draw();
    Ok(())
}

pub(super) fn exercise(parent: &mut Harness, home: &Path) -> anyhow::Result<()> {
    let root = home.canonicalize()?.join("窗口行为");
    fs::create_dir(&root)?;
    let mut h = Harness::new();
    let first = h.win;
    h.text("first draft");
    h.key("cmd-up");
    h.key("cmd-d");
    h.cx.update(|app| {
        editor::launch(app, Start::Settings, 0);
        editor::launch(app, Start::SettingsAt(4), 0);
    });
    h.draw();
    assert_eq!(h.cx.update(|app| app.windows().len()), 2);
    open(&mut h, Start::Text("second draft".into()))?;
    let second = h.win;
    h.apply(|ed, w, cx| {
        w.activate_window();
        w.focus(&ed.focus_handle(cx), cx);
    });
    h.draw();
    assert_eq!(h.cx.update(|app| app.active_window()), Some(second.into()));
    h.act("switch-doc");
    assert_eq!(h.cx.update(|app| app.active_window()), Some(first.into()));
    h.win = first;
    h.draw();
    assert_eq!(h.selected(), "first");
    h.text("edited");
    assert_eq!(h.source(), "edited draft");
    h.act("switch-doc");
    assert_eq!(h.cx.update(|app| app.active_window()), Some(second.into()));
    h.win = second;
    h.draw();
    assert_eq!(h.source(), "second draft");
    h.pass("switch_document_skips_preferences_and_preserves_each_windows_selection");
    h.act("quit");
    h.win =
        h.cx.update(|app| app.active_window().unwrap().downcast::<Editor>().unwrap());
    h.draw();
    h.apply(|ed, _, _| assert_eq!(ed.active_dialog().map(|d| d.0), Some("pending")));
    h.key("escape");
    assert_eq!(h.cx.update(|app| app.windows().len()), 3);
    h.win = first;
    h.draw();
    assert_eq!(h.source(), "edited draft");
    h.win = second;
    h.draw();
    assert_eq!(h.source(), "second draft");
    h.pass("canceling_quit_from_the_save_sheet_keeps_both_dirty_documents_open");
    start_windows(&mut h, &root)?;
    recent_folders(&mut h, &root)?;
    sidebar(&mut h, &root)?;
    parent.checks.extend(h.checks);
    Ok(())
}

fn created_by(h: &mut Harness, command: &str) {
    let before = h.cx.update(|app| app.windows());
    h.act(command);
    let added = h.cx.update(|app| {
        app.windows()
            .into_iter()
            .filter(|w| !before.contains(w))
            .collect::<Vec<_>>()
    });
    assert_eq!(added.len(), 1, "{command}");
    h.win = added[0].downcast::<Editor>().unwrap();
    h.draw();
}

fn start_windows(h: &mut Harness, root: &Path) -> anyhow::Result<()> {
    created_by(h, "new-file");
    assert_eq!(h.source(), "");
    h.text("note 🍃\r\nsecond");
    h.key("cmd-down");
    h.key("cmd-shift-left");
    assert_eq!(h.selected(), "second");
    h.act("properties");
    h.apply(|ed, _, _| assert_eq!(ed.active_dialog().map(|d| d.0), Some("info")));
    h.key("enter");
    assert_eq!(h.selected(), "second");
    assert!(h.apply(|ed, _, _| ed.disabled("copy-path")));
    h.pass("new_file_outside_a_folder_shows_unsaved_properties_and_keeps_the_selection");

    let writer = h.win;
    created_by(h, "licenses");
    let notices = h.source();
    assert!(notices.starts_with("# Milktown\n\nOpen-source components and notices"));
    assert!(notices.contains("## Rust crates"));
    assert!(h.apply(|ed, _, _| ed.is_checked("readonly")));
    h.text("unwanted edit");
    assert_eq!(h.source(), notices);
    h.apply(|ed, w, cx| ed.command("close", w, cx));
    assert!(!h.cx.update(|app| app.windows().contains(&h.win.into())));
    h.win = writer;
    h.draw();
    assert_eq!(h.selected(), "second");
    h.pass("acknowledgements_open_the_packaged_notices_read_only_and_leave_the_draft_selected");

    let path = h.apply(|ed, _, _| {
        ed.file.checkpoint(&ed.doc)?;
        Ok::<_, std::io::Error>(ed.file.recovery.clone())
    })?;
    let saved = serde_json::from_slice(&fs::read(&path)?)?;
    h.apply(|_, w, _| w.remove_window());
    open(h, Start::Recovered(path, saved))?;
    h.act("set:locale:English");
    tick(h);
    h.apply(|ed, _, _| assert_eq!(ed.visible_notice(), Some("Recovered an unsaved document")));
    assert_eq!(h.source(), "note 🍃\r\nsecond");
    assert_eq!(h.selected(), "second");
    h.text("replaced");
    assert_eq!(h.source(), "note 🍃\r\nreplaced");
    h.key("cmd-z");
    assert_eq!(h.selected(), "second");
    h.pass(
        "recovered_window_announces_the_draft_and_preserves_a_reverse_selection_for_replacement",
    );

    let page = root.join("draft.html");
    let markup = "<h2>Chapter</h2><p>Body</p>";
    fs::write(&page, markup)?;
    open(h, Start::external(page.clone()))?;
    let until = Instant::now() + Duration::from_secs(10);
    while h.source().is_empty() {
        assert!(Instant::now() < until, "HTML did not open");
        mac::call("pump", json!({"seconds":0.01}));
        tick(h);
    }
    assert_eq!(h.source(), "## Chapter\n\nBody");
    assert!(h.apply(|ed, _, _| ed.disabled("copy-path")));
    assert_eq!(fs::read_to_string(&page)?, markup);
    h.pass("opening_an_external_html_document_starts_a_markdown_draft_without_overwriting_html");

    let note = root.join("notes.md");
    fs::write(&note, "saved text")?;
    storage::remember(&note, true);
    created_by(h, "reopen");
    assert_eq!(h.source(), "saved text");
    assert_eq!(
        std::env::var("MILKTOWN_TEST_CLIPBOARD").as_deref(),
        Ok("isolated")
    );
    // The isolated native bridge blocks open and reveal before NSWorkspace.
    for key in ["enter", "down"] {
        h.click_button(485., 14., false, MouseButton::Right);
        if key == "down" {
            h.key("down");
            h.key("down");
        }
        h.key("enter");
        h.act("copy-path");
        assert_eq!(copied(), note.to_string_lossy());
        assert_eq!(h.source(), "saved text");
    }
    h.pass("reopen_falls_back_to_recent_files_and_title_ancestor_commands_keep_the_bound_path");
    // The reopened window uses the normal document size. The options
    // chevron follows the centered file icon and the "notes.md" label.
    let x = h.apply(|_, w, _| f32::from(w.viewport_size().width) / 2. + 49.);
    super::pointer::hover(h, (x, 14.));
    h.click(x, 14., false);
    h.key("up");
    h.key("enter");
    h.apply(|ed, _, _| assert_eq!(ed.active_dialog(), Some(("info", "notes.md"))));
    h.key("enter");
    assert_eq!(h.source(), "saved text");
    h.pass("document_title_chevron_opens_properties_for_the_bound_note");
    storage::remove_recent(&note)?;
    Ok(())
}

fn recent_folders(h: &mut Harness, root: &Path) -> anyhow::Result<()> {
    use super::pointer::hover;
    open(h, Start::Blank)?;
    h.act("set:locale:English");
    storage::clear_recent(true)?;
    storage::remember(root, true);
    h.act("recent-folders");
    hover(h, (70., 576.));
    hover(h, (154., 576.));
    h.click(154., 576., false);
    assert_eq!(storage::pinned(), [root]);
    hover(h, (70., 576.));
    h.click(154., 576., false);
    assert!(storage::pinned().is_empty());
    assert_eq!(storage::recent(), [root]);
    hover(h, (70., 576.));
    h.click(174., 576., false);
    assert!(storage::recent().is_empty());
    h.key("escape");
    assert_eq!(fs::read_to_string(root.join("notes.md"))?, "saved text");
    h.pass("recent_folder_row_pins_unpins_and_forgets_without_touching_the_document");
    stale_folders(h, root)?;
    Ok(())
}

fn sidebar(h: &mut Harness, root: &Path) -> anyhow::Result<()> {
    use super::pointer::hover;
    let first = root.join("second.md");
    let second = root.join("third.md");
    fs::write(&first, "second page")?;
    fs::write(&second, "third page")?;
    storage::remember(&first, true);
    h.act("theme:Night");
    h.act("quick");
    h.text("no-such-document");
    h.key("enter");
    assert_eq!(h.source(), "");
    h.key("cmd-a");
    h.text("second");
    hover(h, (480., 95.));
    h.click(480., 95., false);
    assert_eq!(h.source(), "second page");
    h.pass("quick_open_waits_on_an_empty_result_then_opens_the_hovered_match");

    h.act("set:sort:Name");
    h.act("set:treeFiles:Custom");
    h.act("set:filter:*.md");
    h.act("outline");
    h.act("side-mode");
    h.key("down");
    h.key("enter");
    assert!(h.apply(|ed, _, _| ed.is_checked("articles")));
    h.act("search");
    assert!(h.apply(|ed, _, _| ed.is_checked("search")));
    h.act("reveal-sidebar");
    assert!(h.apply(|ed, _, _| ed.is_checked("articles")));
    h.act("locations");
    h.act("location-close");
    h.act("copy-path");
    assert_eq!(copied(), first.to_string_lossy());
    h.pass("reveal_from_search_restores_the_articles_view_and_current_path");

    h.act("reveal-tree");
    tips::paths(h)?;
    h.click_button(78., 165., false, MouseButton::Right);
    h.act("side-info");
    h.apply(|ed, _, _| assert_eq!(ed.active_dialog(), Some(("info", "third.md"))));
    h.key("enter");
    h.click_button(78., 165., false, MouseButton::Right);
    h.act("side-reveal");
    h.act("root-reveal");
    h.click_button(78., 165., false, MouseButton::Right);
    let original = h.win;
    created_by(h, "side-open");
    assert_eq!(h.source(), "third page");
    h.act("copy-path");
    assert_eq!(copied(), second.to_string_lossy());
    h.win = original;
    h.draw();
    assert_eq!(h.source(), "second page");
    h.act("copy-path");
    assert_eq!(copied(), first.to_string_lossy());
    h.pass("sidebar_properties_and_open_in_new_window_target_the_context_row_not_the_writer");
    storage::remove_recent(&first)?;
    Ok(())
}

fn stale_folders(h: &mut Harness, root: &Path) -> anyhow::Result<()> {
    use super::pointer::hover;
    let missing = root.join("removed");
    let expected = std::io::Error::from(std::io::ErrorKind::NotADirectory).to_string();
    for (popup, x, y) in [("recent-folders", 154., 576.), ("locations", 234., 685.)] {
        open(h, Start::Blank)?;
        fs::create_dir(&missing)?;
        storage::remember(&missing, true);
        h.act(popup);
        hover(h, (70., y));
        hover(h, (x, y));
        assert!(h.apply(|ed, _, _| ed.visible_notice().is_none()));
        fs::remove_dir(&missing)?;
        h.click(x, y, false);
        assert!(storage::pinned().is_empty());
        assert_eq!(storage::recent(), [missing.as_path()]);
        h.apply(|ed, _, _| assert_eq!(ed.visible_notice(), Some(expected.as_str()), "{popup}"));
        h.key("escape");
    }
    h.pass("pinning_a_folder_removed_after_opening_either_menu_reports_the_missing_directory");

    let recent = storage::root().join("Recent.json");
    let backup = recent.with_extension("json.bak");
    fs::rename(&recent, &backup)?;
    fs::create_dir(&recent)?;
    open(h, Start::Blank)?;
    h.act("clear_recent");
    h.apply(|ed, _, _| assert_eq!(ed.active_dialog().map(|d| d.0), Some("clear_recent")));
    h.key("enter");
    h.apply(|ed, _, _| {
        assert!(
            ed.visible_notice()
                .is_some_and(|message| !message.is_empty())
        )
    });
    fs::remove_dir(&recent)?;
    fs::rename(&backup, &recent)?;
    assert_eq!(storage::recent(), [missing]);
    h.act("clear_recent");
    h.key("enter");
    assert!(storage::recent().is_empty());
    assert_eq!(fs::read_to_string(root.join("notes.md"))?, "saved text");
    h.pass(
        "clear_recent_reports_a_blocked_history_file_and_succeeds_when_the_location_is_restored",
    );
    Ok(())
}
