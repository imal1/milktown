use super::{Harness, Start, close, dialog, hover, mac, open, pick, wheel};
use gpui::MouseButton;
use milktown::storage;
use serde_json::json;
use std::{fs, path::Path};

pub(super) fn exercise(h: &mut Harness, home: &Path) -> anyhow::Result<()> {
    let previous = h.win;
    let root = home.join("侧栏");
    fs::create_dir(&root)?;
    let file = root.join("note.md");
    fs::write(&file, "原始内容")?;
    open(h, Start::Path(file.clone()), 960.)?;
    h.act("reveal-tree");
    for name in ["../越界", "note.md", "保留"] {
        name_prompt(h, "new-folder", name);
    }
    assert!(!home.join("越界").exists());
    let folder = root.join("保留");
    assert!(folder.is_dir());
    fs::write(folder.join("章.md"), "内容")?;
    name_prompt(h, "new-folder", "保留");
    name_prompt(h, "root-new", "note.md");
    assert_eq!(fs::read_to_string(&file)?, "原始内容");
    assert_eq!(fs::read_dir(&root)?.count(), 2);
    assert_eq!(h.source(), "原始内容");
    h.pass("new_folder_rejects_escape_existing_file_and_duplicate_names");

    h.key("cmd-ctrl-3");
    h.key("end");
    h.act("duplicate");
    h.key("cmd-c");
    h.key("cmd-v");
    assert_eq!(fs::read_to_string(root.join("note copy.md"))?, "原始内容");
    assert_eq!(fs::read_to_string(root.join("note copy 2.md"))?, "原始内容");
    h.key("home");
    h.act("duplicate");
    assert_eq!(fs::read_to_string(root.join("保留 copy/章.md"))?, "内容");
    h.act("copy-path");
    assert_eq!(mac::call("paste", json!({}))["text"], json!(&folder));
    h.act("erase-start");
    dialog(h, "side-trash");
    h.key("escape");
    assert!(folder.is_dir());
    h.pass("tree_duplicate_numbers_names_recurses_directory_and_cancels_trash");

    h.key("cmd-ctrl-3");
    h.key("end");
    name_prompt(h, "rename", "改名.md");
    let renamed = root.join("改名.md");
    assert!(renamed.is_file() && !file.exists());
    h.act("side-undo");
    assert!(!renamed.exists() && file.is_file());
    h.act("side-undo");
    h.key("cmd-ctrl-3");
    h.key("end");
    h.key("cmd-c");
    pick(h, "side-copy-to", &[&folder]);
    let copy = folder.join("note.md");
    assert_eq!(fs::read_to_string(&copy)?, "原始内容");
    assert!(file.is_file());
    fs::remove_file(&copy)?;
    pick(h, "side-move-to", &[&folder]);
    assert_eq!(fs::read_to_string(&copy)?, "原始内容");
    assert!(!file.exists());
    h.act("side-undo");
    assert!(!copy.exists() && file.is_file());
    h.pass("sidebar_rename_choose_copy_and_move_destinations_and_undo");
    close(h, previous);
    library(h, home)?;
    quick(h, home)?;
    headings(h)?;
    search(h, home)?;
    Ok(())
}

fn name_prompt(h: &mut Harness, action: &str, value: &str) {
    h.act(action);
    h.apply(|ed, _, _| assert!(ed.active_dialog().is_some()));
    h.key("cmd-a");
    h.text(value);
    h.key("enter");
}

fn library(h: &mut Harness, home: &Path) -> anyhow::Result<()> {
    let previous = h.win;
    let root = home.join("排序");
    fs::create_dir(&root)?;
    let nested = root.join("子目录");
    fs::create_dir(&nested)?;
    let a = nested.join("note 2.md");
    let b = root.join("note 10.md");
    fs::write(&a, "二")?;
    fs::write(&b, "十")?;
    fs::write(root.join("ignored.pdf"), "附件")?;
    fs::write(root.join("目录.md"), "排除")?;
    storage::clear_recent(true)?;
    storage::remember(&a, true);
    storage::remember(&nested, true);
    open(h, Start::Path(root.clone()), 960.)?;
    h.act("set:articleFiles:Custom");
    h.act("set:articleFilter:note ?.md,note 1*.md,!目录*");
    h.act("set:groupFolders:false");
    h.act("set:sort:Natural");
    h.key("cmd-ctrl-2");
    h.key("home");
    h.key("left");
    h.key("right");
    h.key("enter");
    assert_eq!(h.source(), "二");
    h.act("set:reverse:true");
    h.key("cmd-ctrl-2");
    h.key("home");
    h.key("enter");
    assert_eq!(h.source(), "十");
    h.act("set:reverse:false");
    fs::File::open(&a)?
        .set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1000000000))?;
    h.act("set:sort:Modified");
    h.key("cmd-ctrl-2");
    h.key("home");
    h.key("enter");
    assert_eq!(h.source(), "十");
    h.act("set:sort:Created");
    h.key("cmd-ctrl-2");
    h.text("note 2");
    h.key("enter");
    assert_eq!(h.source(), "二");
    h.pass("ungrouped_library_natural_and_date_sorts_search_across_folders");

    h.act("reveal-tree");
    hover(h, 76., 75.);
    h.click_button(76., 75., false, MouseButton::Right);
    h.key("escape");
    h.act(&format!("pin:{}", root.display()));
    h.key("escape");
    h.act("folder-menu");
    h.key("escape");
    assert!(storage::pinned().contains(&root));
    h.act(&format!("loc-unpin:{}", root.display()));
    h.key("escape");
    assert!(!storage::pinned().contains(&root));
    h.act(&format!("forget-location:{}", nested.display()));
    h.key("escape");
    assert!(!storage::recent().contains(&nested) && nested.exists());
    storage::clear_recent(true)?;
    h.pass("sidebar_folder_menu_pin_unpin_and_forget_preserve_on_disk_contents");

    locations(h, home, &nested)?;
    for i in 0..40 {
        fs::write(root.join(format!("index-{i:02}.md")), format!("记录 {i}"))?;
    }
    h.act("set:sort:Name");
    h.act("set:groupFolders:true");
    h.act("side-collapse");
    h.key("cmd-ctrl-3");
    h.key("home");
    hover(h, 82., 108.);
    wheel(h, 82., 108., -300.);
    h.click(82., 106., false);
    assert_eq!(h.source(), "记录 9");
    h.pass("scrolling_over_tree_opens_the_visible_row_after_wheel");
    close(h, previous);
    Ok(())
}

fn locations(h: &mut Harness, home: &Path, nested: &Path) -> anyhow::Result<()> {
    // Tips use the system clock. Let them appear before clicking the control.
    let pause = |h: &mut Harness, x, y| {
        hover(h, x, y);
        std::thread::sleep(std::time::Duration::from_millis(540));
        h.apply(|ed, w, cx| ed.tick(w, cx));
        h.draw();
    };
    storage::remember(nested, true);
    hover(h, 90., 39.);
    hover(h, 20., 39.);
    h.act("locations");
    pause(h, 141., 633.);
    h.click(141., 633., false);
    pause(h, 72., 685.);
    pause(h, 234., 685.);
    h.click(234., 685., false);
    assert!(storage::pinned().contains(&nested.to_owned()));
    pause(h, 234., 685.);
    h.click(234., 685., false);
    assert!(!storage::pinned().contains(&nested.to_owned()));
    pause(h, 251., 685.);
    h.click(251., 685., false);
    assert!(!storage::recent().contains(&nested.to_owned()));
    assert_eq!(fs::read_to_string(nested.join("note 2.md"))?, "二");
    h.key("escape");
    h.pass("location_controls_work_over_tooltips_without_deleting_folder_contents");

    for i in 0..24 {
        let path = home.join(format!("位置-{i}"));
        fs::create_dir(&path)?;
        storage::remember(&path, true);
    }
    h.act("locations");
    hover(h, 250., 25.);
    wheel(h, 80., 575., -1200.);
    hover(h, 80., 685.);
    h.click(251., 685., false);
    assert_eq!(storage::recent().len(), 23);
    assert!(!storage::recent().contains(&home.join("位置-0")));
    h.key("escape");
    storage::clear_recent(true)?;
    h.pass("long_location_menu_scrolls_to_and_forgets_the_oldest_directory");
    Ok(())
}

fn headings(h: &mut Harness) -> anyhow::Result<()> {
    let previous = h.win;
    open(h, Start::Blank, 960.)?;
    h.act("outline-popover");
    h.key("escape");
    h.act("reveal-tree");
    h.key("cmd-shift-o");
    h.key("escape");
    h.key("cmd-ctrl-2");
    hover(h, 80., 681.);
    h.key("cmd-ctrl-3");
    h.act("search");
    h.text("未打开文件夹");
    hover(h, 20., 35.);
    h.click(20., 35., false);
    h.act("sidebar");
    let start = "# Alpha\n\n## Beta\n\n### Hidden\n\n# Gamma\n\n";
    let original = format!("{start}{}", "保留正文\n\n".repeat(55));
    h.text(&original);
    h.act("set:outlineLevel:2");
    h.act("outline");
    hover(h, 95., 42.);
    h.click_button(85., 78., false, MouseButton::Right);
    h.key("escape");
    h.act("fold-outline");
    h.click(39., 76., false);
    h.click(87., 107., false);
    h.key("cmd-d");
    assert_eq!(h.selected(), "Gamma");
    h.click(39., 76., false);
    h.click(87., 107., false);
    h.key("cmd-d");
    assert_eq!(h.selected(), "Beta");
    h.act("side-collapse");
    h.act("side-expand");
    h.act("flat-outline");
    h.click(87., 134., false);
    h.key("cmd-d");
    assert_eq!(h.selected(), "Gamma");
    h.pass("outline_disclosure_collapses_descendants_respects_depth_and_reopens");

    h.act("side-filter");
    h.text("Beta");
    h.key("enter");
    h.key("cmd-d");
    assert_eq!(h.selected(), "Beta");
    h.act("side-clear");
    wheel(h, 565., 242., -900.);
    h.act("outline-popover");
    h.key("escape");
    h.act("highlight-current");
    assert_eq!(h.selected(), "Beta");
    assert_eq!(h.source(), original);
    h.pass("filtered_outline_and_scrolled_highlight_leave_heading_selection_intact");
    h.key("cmd-w");
    h.apply(|ed, w, cx| ed.command("secondary", w, cx));
    h.win = previous;
    Ok(())
}

fn search(h: &mut Harness, home: &Path) -> anyhow::Result<()> {
    let previous = h.win;
    let root = home.join("全局搜索");
    fs::create_dir(&root)?;
    let first = root.join("a.md");
    let first_line = format!("target {} target", "x".repeat(168));
    let text = format!("{first_line}\n末尾前 target\n最后 target");
    fs::write(&first, &text)?;
    fs::write(root.join("binary.md"), b"binary\0file")?;
    fs::write(root.join("corrupt.md"), [0xfe, 0xff, 1])?;
    fs::write(
        root.join("legacy.md"),
        storage::encode_text("旧文章内容", "GB18030")?,
    )?;
    for i in 0..18 {
        fs::write(
            root.join(format!("row-{i:02}.md")),
            format!("行 {i} target"),
        )?;
    }
    open(h, Start::Path(root.clone()), 960.)?;
    h.act("articles");
    h.key("cmd-ctrl-3");
    h.key("end");
    h.key("tab");
    h.act("search");
    h.text("target");
    hover(h, 84., 110.);
    h.click(76., 141., false);
    h.act("root-refresh");
    h.click(76., 141., false);
    assert_eq!(h.source(), text);
    h.text("⟦");
    assert_eq!(
        h.source(),
        format!("{first_line}\n末尾前 target\n最后 ⟦target")
    );
    h.key("cmd-z");
    assert_eq!(h.source(), text);
    h.pass("expanded_search_survives_refresh_and_opens_third_matching_line");

    h.act("search");
    h.text("target");
    h.key("down");
    h.key("down");
    h.key("enter");
    h.text("▏");
    assert!(
        h.source()
            .starts_with(&format!("target {} ▏target", "x".repeat(168)))
    );
    h.key("cmd-z");
    h.act("search");
    h.text("target");
    hover(h, 72., 130.);
    wheel(h, 72., 130., -2000.);
    h.click(78., 646., false);
    assert_eq!(h.source(), "行 17 target");
    h.pass("long_line_search_selects_second_hit_and_scroll_reaches_last_valid_file");
    close(h, previous);
    Ok(())
}

fn quick(h: &mut Harness, home: &Path) -> anyhow::Result<()> {
    let previous = h.win;
    let root = home.join("快速打开");
    let nested = root.join("deep/".repeat(50));
    fs::create_dir_all(&nested)?;
    let hidden = nested.join("deep.md");
    fs::write(&hidden, "超过层级限制")?;
    let denied = root.join("私有");
    fs::create_dir(&denied)?;
    fs::write(denied.join("blocked.md"), "私有笔记")?;
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(&denied, fs::Permissions::from_mode(0o000))?;
    let a = root.join("first.md");
    let b = root.join("second.md");
    fs::write(&a, "第一页")?;
    fs::write(&b, "第二页")?;
    open(h, Start::Path(root.clone()), 960.)?;
    storage::clear_recent(true)?;
    storage::remember(&a, true);
    storage::remember(&b, true);
    // Send navigation before the background catalog has a chance to finish.
    h.apply(|ed, w, cx| {
        ed.command("quick", w, cx);
        ed.command("down", w, cx);
    });
    h.draw();
    h.key("enter");
    assert_eq!(h.source(), "第一页");
    h.apply(|ed, w, cx| {
        ed.command("quick", w, cx);
        ed.command("escape", w, cx);
    });
    h.draw();
    h.key("cmd-down");
    h.text("续写");
    assert_eq!(h.source(), "第一页续写");
    h.key("cmd-z");
    h.pass("quick_open_keeps_early_keyboard_selection_and_escape_cancels_background_scan");

    h.act("search");
    h.text("私有笔记");
    h.key("enter");
    assert_eq!(h.source(), "第一页");
    h.key("cmd-a");
    h.text("层级限制");
    h.key("enter");
    assert_eq!(h.source(), "第一页");
    h.key("cmd-a");
    h.text("第二页");
    h.key("enter");
    assert_eq!(h.source(), "第二页");
    assert_eq!(fs::read_to_string(&hidden)?, "超过层级限制");
    fs::set_permissions(&denied, fs::Permissions::from_mode(0o700))?;
    h.act("search");
    h.text("私有笔记");
    h.key("enter");
    assert_eq!(h.source(), "私有笔记");
    close(h, previous);
    h.pass("search_respects_depth_and_skips_unreadable_directories_until_permission_returns");
    Ok(())
}

pub(super) fn background_scan(parent: &mut Harness, home: &Path) -> anyhow::Result<()> {
    use super::{Editor, px, size};
    use gpui::AppContext;
    use milktown::{editor::Runtime, settings::Prefs};
    use std::time::{Duration, Instant};

    let root = home.join("异步扫描");
    let nested = root.join("Volume");
    fs::create_dir_all(&nested)?;
    let file = nested.join("chapter.md");
    fs::write(&file, "旧版")?;
    assert_eq!(mac::call("version", json!({"path":&file})), true);
    fs::write(&file, "新版本")?;
    storage::clear_recent(true)?;

    // This headless window needs the normal sidebar worker and GPUI timer.
    // Disable operations outside the fixture, especially AppKit recent items.
    let mut h = Harness::new();
    let previous = h.win;
    let mut prefs = Prefs::default();
    for key in [
        "recent",
        "autoSave",
        "autoUpdate",
        "online",
        "follow",
        "spell",
        "top",
        "quitLast",
    ] {
        prefs.set(key, false);
    }
    prefs.set("locale", "English");
    h.cx.update(|app| app.set_global(Runtime::new(prefs, false)));
    h.win = h.cx.open_window(size(px(960.), px(700.)), |w, app| {
        app.new(|cx| Editor::new(Start::Path(root), w, cx))
    })?;
    h.draw();
    h.key("cmd-ctrl-3");
    for key in ["home", "right", "right", "enter"] {
        h.key(key);
    }
    let until = Instant::now() + Duration::from_secs(5);
    while h.source() != "新版本" {
        assert!(
            Instant::now() < until,
            "queued navigation did not open the chapter"
        );
        std::thread::sleep(Duration::from_millis(10));
        h.cx.advance_clock(Duration::from_millis(260));
        h.draw();
    }
    assert!(storage::recent().is_empty());
    h.act("history");
    h.cx.advance_clock(Duration::from_millis(260));
    h.draw();
    dialog(&mut h, "history");
    h.key("enter");
    assert_eq!(h.source(), "旧版");
    h.key("cmd-z");
    assert_eq!(h.source(), "新版本");
    close(&mut h, previous);
    assert_eq!(fs::read_to_string(&file)?, "新版本");
    parent.pass("background_tree_scan_queues_keyboard_navigation_and_runs_version_timers");
    Ok(())
}
