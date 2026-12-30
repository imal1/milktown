use super::{windows::open, *};
use milktown::{editor::Runtime, settings::Prefs};
use std::{fs, path::Path};

fn preview_ink(h: &mut Harness, y0: f32) -> anyhow::Result<usize> {
    // Take the right half of the first line of its excerpt. A file
    // containing just "x" has no glyphs here, even when selected.
    let image = h.cx.capture_screenshot(h.win.into())?;
    let scale = h.apply(|_, w, _| w.scale_factor());
    let mut ink = 0;
    for y in (y0 * scale) as u32..((y0 + 18.) * scale) as u32 {
        let background = image.get_pixel((18. * scale) as u32, y);
        for x in (104. * scale) as u32..(218. * scale) as u32 {
            if image.get_pixel(x, y).0[0].abs_diff(background.0[0]) > 24 {
                ink += 1;
            }
        }
    }
    Ok(ink)
}

pub(super) fn exercise(parent: &mut Harness, home: &Path) -> anyhow::Result<()> {
    long_list(parent, home)?;
    let root = home.canonicalize()?.join("文章摘要");
    fs::create_dir(&root)?;
    let note = root.join("only.md");
    fs::write(&note, "x")?;
    let mut h = Harness::new();
    // The regular runtime scans and loads previews asynchronously. Keep
    // preferences and the only document inside the harness's private home.
    let mut prefs = Prefs::default();
    for key in [
        "recent",
        "autoSave",
        "saveOnSwitch",
        "autoUpdate",
        "online",
        "follow",
        "spell",
        "recovery",
        "quitLast",
    ] {
        prefs.set(key, false);
    }
    prefs.set("locale", "English");
    prefs.set("eol", "CRLF");
    prefs.set("top", true);
    prefs.set("sort", "Name");
    shutdown(parent, &note, prefs.clone())?;
    h.cx.update(|app| app.set_global(Runtime::new(prefs, false)));
    open(&mut h, Start::Path(note.clone()))?;
    let writer = h.win;
    let draft = "修改中的长摘要将在文稿列表中显示，不写回磁盘。";
    h.key("cmd-a");
    h.text(draft);
    open(&mut h, Start::Path(root.clone()))?;
    h.act("articles");
    let until = Instant::now() + Duration::from_secs(5);
    while preview_ink(&mut h, 98.)? < 60 {
        assert!(
            Instant::now() < until,
            "the article preview never showed the other window's longer draft"
        );
        std::thread::sleep(Duration::from_millis(20));
        h.cx.advance_clock(Duration::from_millis(255));
        h.draw();
    }
    assert_eq!(preview_ink(&mut h, 186.)?, 0);
    fs::write(
        root.join("zzz.md"),
        "第二份文章由编辑器外部新建，列表自动出现该摘要。",
    )?;
    let until = Instant::now() + Duration::from_secs(8);
    while preview_ink(&mut h, 186.)? < 60 {
        assert!(
            Instant::now() < until,
            "new article did not appear in the open library"
        );
        std::thread::sleep(Duration::from_millis(100));
        h.cx.advance_clock(Duration::from_millis(255));
        h.draw();
    }
    parent.pass("article_list_automatically_loads_a_new_file_created_outside_the_editor");
    h.key("home");
    h.key("enter");
    assert_eq!(h.cx.update(|app| app.active_window()), Some(writer.into()));
    h.win = writer;
    h.draw();
    assert_eq!(h.source(), draft);
    assert_eq!(fs::read_to_string(&note)?, "x");
    parent.pass("article_preview_uses_the_unsaved_draft_and_activates_its_existing_window");
    open(&mut h, Start::Blank)?;
    assert!(h.apply(|ed, _, _| ed.is_checked("crlf") && ed.is_checked("top")));
    h.text("new");
    h.key("enter");
    h.text("line");
    assert_eq!(h.source(), "new\r\n\r\nline");
    let prefs = home.join("Preferences.json");
    let original = fs::read(&prefs).ok();
    if original.is_some() {
        fs::remove_file(&prefs)?;
    }
    fs::create_dir(&prefs)?;
    assert!(h.apply(|ed, _, _| ed.visible_notice().is_none()));
    h.act("top");
    h.apply(|ed, _, _| {
        assert!(
            ed.visible_notice()
                .is_some_and(|message| !message.is_empty())
        );
        assert!(!ed.is_checked("top"));
    });
    assert_eq!(h.source(), "new\r\n\r\nline");
    fs::remove_dir(&prefs)?;
    open(&mut h, Start::SettingsAt(1))?;
    h.act("set:typewriter:true");
    h.act("set:focus:true");
    let saved = Prefs::load(false);
    assert!(saved.on("typewriter") && saved.on("focus") && !saved.on("top"));
    parent.pass(
        "preferences_write_failure_leaves_the_draft_intact_and_the_next_change_retries_persistence",
    );
    h.win = writer;
    h.draw();
    h.apply(|ed, _, _| {
        assert!(ed.is_checked("writer"));
        assert!(ed.is_checked("focus"));
        assert!(!ed.is_checked("top"));
    });
    assert_eq!(h.source(), draft);
    assert_eq!(fs::read_to_string(&note)?, "x");
    if let Some(bytes) = original {
        fs::write(prefs, bytes)?;
    } else {
        fs::remove_file(prefs)?;
    }
    parent.pass("new_document_uses_crlf_and_existing_windows_follow_shared_writer_focus_and_top_preferences");
    Ok(())
}

fn long_list(parent: &mut Harness, home: &Path) -> anyhow::Result<()> {
    let dir = home.canonicalize()?.join("长文章列表");
    fs::create_dir(&dir)?;
    for i in 0..150 {
        fs::write(
            dir.join(format!("article-{i:03}.md")),
            format!("entry {i:03}"),
        )?;
    }
    let mut h = Harness::new();
    open(&mut h, Start::Path(dir.clone()))?;
    h.act("set:sort:Name");
    h.act("articles");
    assert!(h.apply(|ed, _, _| ed.is_checked("articles")));
    assert_eq!(preview_ink(&mut h, 98.)?, 0);
    for _ in 0..24 {
        pointer::wheel(&mut h, 80., 240., -6. * 88.);
    }
    let replacement = "重新载入已移出视口的首篇文稿，更长的文字会出现在列表摘要中。";
    let first = dir.join("article-000.md");
    fs::write(&first, replacement)?;
    pointer::wheel(&mut h, 80., 240., 16000.);
    assert!(preview_ink(&mut h, 98.)? > 60);
    h.click(80., 98., false);
    assert_eq!(h.source(), replacement);
    parent.pass(
        "scrolling_back_through_a_long_article_list_reloads_a_changed_preview_before_opening",
    );

    h.act("search");
    h.text("entry");
    h.key("down");
    h.key("pagedown");
    h.key("pageup");
    h.key("enter");
    assert_eq!(h.source(), "entry 001");
    h.text("selected ");
    assert_eq!(h.source(), "selected entry 001");
    assert_eq!(fs::read_to_string(first)?, replacement);
    parent.pass("page_down_and_page_up_in_folder_search_return_to_the_first_matching_article");
    Ok(())
}

fn shutdown(parent: &mut Harness, note: &Path, mut prefs: Prefs) -> anyhow::Result<()> {
    let mut writer = Harness::new();
    prefs.set("recovery", true);
    writer
        .cx
        .update(|app| app.set_global(Runtime::new(prefs, false)));
    open(&mut writer, Start::Path(note.to_owned()))?;
    writer.key("cmd-a");
    writer.text(&"part ".repeat(500));
    pointer::wheel(&mut writer, 470., 225., 480.);
    writer.cx.advance_clock(Duration::from_millis(255));
    writer.key("cmd-a");
    writer.text("unsaved draft");
    writer.key("cmd-shift-left");
    assert_eq!(writer.selected(), "unsaved draft");
    let recovery = writer.apply(|ed, w, cx| {
        ed.command("quick", w, cx);
        ed.file.recovery.clone()
    });
    // The headless context runs GPUI's on_app_quit observers on drop.
    // Do not advance the clock between the final edit and termination.
    drop(writer);
    assert!(
        recovery.is_file(),
        "shutdown did not checkpoint the dirty draft"
    );
    let data = serde_json::from_slice(&fs::read(&recovery)?)?;
    let mut restored = Harness::new();
    open(&mut restored, Start::Recovered(recovery, data))?;
    assert_eq!(restored.source(), "unsaved draft");
    assert_eq!(restored.selected(), "unsaved draft");
    assert_eq!(fs::read_to_string(note)?, "x");
    let restored_path = restored.apply(|ed, _, _| ed.file.recovery.clone());
    fs::remove_file(restored_path)?;
    parent.pass(
        "shutdown_during_quick_open_recovers_the_last_edit_and_selection_without_saving_to_disk",
    );
    Ok(())
}
