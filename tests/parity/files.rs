//! Files created by the editor stay below the harness's temporary support directory.
use super::files_picker::pick;
use super::{Editor, Harness, Start, mac, px, size};
use gpui::{AppContext, WindowHandle};
use serde_json::json;
use std::{fs, path::Path};

#[path = "files_drag.rs"]
mod drag;
#[path = "files_moves.rs"]
mod moves;
#[path = "files_sidebar.rs"]
mod sidebar;
#[path = "files_versions.rs"]
mod versions;

pub(super) fn exercise(parent: &mut Harness, home: &Path) -> anyhow::Result<()> {
    // Save All and session restoration must not see unrelated, untitled drafts.
    let mut h = Harness::new();
    let home = home.canonicalize()?;
    sidebar::background_scan(&mut h, &home)?;
    creation(&mut h, &home)?;
    windows(&mut h, &home)?;
    save_and_import(&mut h, &home)?;
    encoding(&mut h, &home)?;
    monitor(&mut h, &home)?;
    versions::exercise(&mut h, &home)?;
    sidebar::exercise(&mut h, &home)?;
    drag::exercise(&mut h, &home)?;
    moves::exercise(&mut h, &home)?;
    session(&mut h, &home)?;
    parent.checks.extend(h.checks);
    Ok(())
}

fn open(h: &mut Harness, start: Start, width: f32) -> anyhow::Result<()> {
    h.win = h.cx.open_window(size(px(width), px(700.)), |w, app| {
        app.new(|cx| Editor::new(start, w, cx))
    })?;
    h.draw();
    h.act("set:locale:English");
    h.act("set:autoSave:false");
    Ok(())
}

fn new_window(h: &mut Harness, action: impl FnOnce(&mut Harness)) -> WindowHandle<Editor> {
    let previous = h.cx.update(|cx| cx.windows());
    action(h);
    let added = h.cx.update(|cx| {
        cx.windows()
            .into_iter()
            .filter(|w| !previous.contains(w))
            .filter_map(|w| w.downcast::<Editor>())
            .collect::<Vec<_>>()
    });
    assert_eq!(added.len(), 1);
    added[0]
}

fn close(h: &mut Harness, next: WindowHandle<Editor>) {
    h.apply(|ed, w, cx| ed.command("close", w, cx));
    assert!(!h.cx.update(|cx| cx.windows().contains(&h.win.into())));
    h.win = next;
    h.draw();
}

fn dialog(h: &mut Harness, id: &str) {
    h.apply(|ed, _, _| assert_eq!(ed.active_dialog().map(|d| d.0), Some(id)));
}

fn creation(h: &mut Harness, home: &Path) -> anyhow::Result<()> {
    let previous = h.win;
    let root = home.join("文件操作");
    fs::create_dir(&root)?;
    let first = root.join("原稿.md");
    fs::write(&first, "第一稿")?;
    open(h, Start::Path(first.clone()), 960.)?;
    h.act("reveal-tree");
    h.act("root-new");
    h.key("cmd-a");
    h.text("第二稿");
    h.key("enter");
    let created = root.join("第二稿.md");
    assert!(created.is_file());
    assert_eq!(h.source(), "");
    h.text("新内容");
    h.key("cmd-s");
    assert_eq!(fs::read_to_string(&created)?, "新内容");
    assert_eq!(fs::read_to_string(&first)?, "第一稿");
    h.pass("new_file_in_tree_adds_default_extension_and_saves_separately");
    let output = root.join("单独保存.md");
    h.key("cmd-down");
    h.text("，追加");
    pick(h, "save-as", &[]);
    assert!(!output.exists());
    assert_eq!(h.source(), "新内容，追加");
    assert_eq!(fs::read_to_string(&created)?, "新内容");
    pick(h, "save-as", &[&output]);
    assert_eq!(fs::read_to_string(&output)?, "新内容，追加");
    assert_eq!(fs::read_to_string(&created)?, "新内容");
    h.pass("save_as_writes_selected_copy_and_keeps_original_bytes");
    let archive = root.join("归档");
    fs::create_dir(&archive)?;
    let other = archive.join("旧文稿.md");
    fs::write(&other, "旧内容")?;
    pick(h, "folder", &[&archive]);
    h.key("cmd-ctrl-3");
    h.key("home");
    h.key("cmd-c");
    assert_eq!(mac::call("paste-file-list", json!({})), json!([&other]));
    assert_eq!(h.source(), "新内容，追加");
    h.pass("open_panel_accepts_folder_and_preserves_the_current_document");
    close(h, previous);
    Ok(())
}

fn windows(h: &mut Harness, home: &Path) -> anyhow::Result<()> {
    let root = home.join("窗口存储");
    fs::create_dir(&root)?;
    let left = root.join("开头.md");
    let right = root.join("结尾.md");
    fs::write(&left, "上篇\r\n正文")?;
    fs::write(&right, "下篇")?;
    let first = h.win;
    let second = new_window(h, |h| pick(h, "open", &[&left, &right]));
    assert_eq!(h.source(), "上篇\r\n正文");
    h.act("set:finalNewline:true");
    h.key("cmd-down");
    h.text("甲");
    h.key("cmd-a");
    h.win = second;
    h.draw();
    assert_eq!(h.source(), "下篇");
    h.key("cmd-down");
    h.text("乙");
    pick(h, "save-as", &[&left]);
    assert_eq!(fs::read_to_string(&left)?, "上篇\r\n正文");
    assert_eq!(fs::read_to_string(&right)?, "下篇");
    assert_eq!(h.source(), "下篇乙");
    h.act("save-all");
    assert_eq!(fs::read_to_string(&left)?, "上篇\r\n正文甲\r\n");
    assert_eq!(fs::read_to_string(&right)?, "下篇乙");
    close(h, first);
    assert_eq!(h.selected(), "上篇\r\n正文甲");
    h.pass("open_multiple_save_all_respects_window_ownership_crlf_and_selection");

    let moved = root.join("归档.md");
    h.apply(|ed, w, cx| ed.relocate(&right, &moved, w, cx));
    h.draw();
    h.win = new_window(h, |h| h.act("reopen"));
    h.draw();
    assert_eq!(h.source(), "下篇乙");
    h.key("cmd-alt-p");
    assert_eq!(mac::call("paste", json!({}))["text"], json!(&moved));
    h.key("cmd-down");
    h.text("追加");
    h.act("share");
    dialog(h, "share-save");
    h.key("enter");
    assert_eq!(fs::read_to_string(&moved)?, "下篇乙追加");
    fs::write(&moved, "外部版本")?;
    h.act("share");
    assert_eq!(h.source(), "下篇乙追加");
    assert_eq!(fs::read_to_string(&moved)?, "外部版本");
    h.pass("reopen_tracks_rename_and_sharing_saves_only_after_confirmation");

    h.text("丙");
    h.key("cmd-s");
    dialog(h, "conflict");
    let fork = root.join("保留两份.md");
    pick(h, "accept", &[&fork]);
    assert_eq!(fs::read_to_string(&moved)?, "外部版本");
    assert_eq!(fs::read_to_string(&fork)?, "下篇乙追加丙");
    fs::remove_file(&fork)?;
    h.text("丁");
    h.key("cmd-s");
    dialog(h, "conflict");
    assert!(!fork.exists());
    h.act("secondary");
    assert_eq!(fs::read_to_string(&fork)?, "下篇乙追加丙丁");
    assert_eq!(fs::read_to_string(&moved)?, "外部版本");
    h.pass("external_change_save_copy_and_explicit_overwrite_after_deletion");
    close(h, first);
    Ok(())
}

fn hover(h: &mut Harness, x: f32, y: f32) {
    h.cx.update_window(h.win.into(), |_, w, cx| {
        w.simulate_mouse_move(gpui::point(px(x), px(y)), cx)
    })
    .unwrap();
    h.draw();
}

fn wheel(h: &mut Harness, x: f32, y: f32, dy: f32) {
    use gpui::{PlatformInput, ScrollDelta, ScrollEvent, point};
    h.cx.update_window(h.win.into(), |_, w, cx| {
        w.dispatch_event(
            PlatformInput::Scroll(ScrollEvent {
                position: point(px(x), px(y)),
                delta: ScrollDelta::Pixels(point(px(0.), px(dy))),
                ..Default::default()
            }),
            cx,
        );
    })
    .unwrap();
    h.draw();
}

fn save_and_import(h: &mut Harness, home: &Path) -> anyhow::Result<()> {
    let previous = h.win;
    let root = home.join("保存和导入");
    fs::create_dir(&root)?;
    let note = root.join("命名.md");
    open(h, Start::Blank, 960.)?;
    h.act("history");
    h.text("# 初稿 / 序章\n\n正文");
    h.key("cmd-w");
    dialog(h, "pending");
    pick(h, "accept", &[]);
    h.text("续写");
    assert_eq!(h.source(), "# 初稿 / 序章\n\n正文续写");
    assert_eq!(fs::read_dir(&root)?.count(), 0);
    pick(h, "save", &[&note]);
    assert_eq!(fs::read_to_string(&note)?, "# 初稿 / 序章\n\n正文续写");
    h.pass("cancel_save_during_close_keeps_untitled_draft_editable");

    let import = root.join("导入.md");
    fs::write(&import, "导入文本")?;
    h.text("修改");
    pick(h, "import", &[&import]);
    dialog(h, "pending");
    h.key("enter");
    assert_eq!(h.source(), "导入文本");
    assert_eq!(fs::read_to_string(&note)?, "# 初稿 / 序章\n\n正文续写修改");
    h.act("set:applyLocal:false");
    h.act("set:relative:true");
    h.act("set:dotSlash:false");
    h.key("cmd-down");
    let one = root.join("一.png");
    let two = root.join("二.png");
    for target in [&one, &two] {
        image::RgbaImage::from_pixel(4, 4, image::Rgba([0, 128, 128, 255])).save(target)?;
    }
    pick(h, "image-local", &[&one, &two]);
    assert_eq!(h.source(), "导入文本![一.png](一.png)\n\n![二.png](二.png)");
    h.key("cmd-z");
    pick(h, "image-local", &[&note]);
    assert_eq!(h.source(), "导入文本[命名.md](命名.md)");
    h.key("cmd-z");
    assert_eq!(h.source(), "导入文本");
    pick(h, "export-html", &[]);
    assert!(!root.join("导入.html").exists());
    assert_eq!(fs::read_to_string(&import)?, "导入文本");
    h.pass("import_after_saving_opens_markdown_and_picker_inserts_two_images_as_one_edit");

    h.act("source");
    h.act("goto:0");
    h.act(&format!("import:{}", note.display()));
    h.text("!");
    assert_eq!(h.source(), "!# 初稿 / 序章\n\n正文续写修改");
    h.key("cmd-z");
    close(h, previous);
    open(h, Start::Settings, 720.)?;
    pick(h, "general:folder", &[&root]);
    assert_eq!(
        h.apply(|ed, _, _| milktown::editor::initial_path(&ed.prefs)),
        Some(root.clone())
    );
    let settings = h.win;
    h.win = new_window(h, |h| h.act(&format!("open:{}", note.display())));
    h.draw();
    assert_eq!(h.source(), "# 初稿 / 序章\n\n正文续写修改");
    close(h, settings);
    close(h, previous);
    h.pass("source_import_starts_at_raw_offset_and_preferences_open_documents_separately");
    Ok(())
}

fn encoding(h: &mut Harness, home: &Path) -> anyhow::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let previous = h.win;
    let root = home.join("编码");
    fs::create_dir(&root)?;
    let original = root.join("legacy.md");
    fs::write(&original, b"Caf\xe9\r\n")?;
    open(h, Start::Path(original.clone()), 960.)?;
    h.act("encoding:windows-1252");
    assert_eq!(h.source(), "Café\r\n");
    h.act("encoding:UTF-8");
    dialog(h, "open-failed");
    pick(h, "secondary", &[]);
    assert_eq!(h.source(), "Café\r\n");
    h.key("cmd-down");
    h.text("汉字");
    h.key("cmd-s");
    assert_eq!(fs::read(&original)?, b"Caf\xe9\r\n");
    assert_eq!(h.source(), "Café\r\n汉字");
    pick(h, "utf8-copy", &[&original]);
    assert_eq!(fs::read(&original)?, b"Caf\xe9\r\n");
    let output = root.join("转换.md");
    fs::set_permissions(&root, fs::Permissions::from_mode(0o500))?;
    pick(h, "utf8-copy", &[&output]);
    fs::set_permissions(&root, fs::Permissions::from_mode(0o700))?;
    assert!(!output.exists());
    assert_eq!(h.source(), "Café\r\n汉字");
    let writer = h.win;
    h.win = new_window(h, |h| pick(h, "utf8-copy", &[&output]));
    h.draw();
    assert_eq!(h.source(), "Café\r\n汉字");
    assert_eq!(fs::read_to_string(&output)?, "Café\r\n汉字");
    close(h, writer);
    h.act("encoding:Auto");
    dialog(h, "pending");
    h.act("secondary");
    assert_eq!(h.source(), "Café\r\n");
    assert_eq!(fs::read(&original)?, b"Caf\xe9\r\n");
    h.pass("encoding_retry_and_utf8_copy_preserve_unrepresentable_edits_and_legacy_bytes");

    let denied = root.join("无权限.md");
    fs::write(&denied, "恢复权限")?;
    fs::set_permissions(&denied, fs::Permissions::from_mode(0o000))?;
    h.act(&format!("open:{}", denied.display()));
    fs::set_permissions(&denied, fs::Permissions::from_mode(0o600))?;
    dialog(h, "open-failed");
    assert_eq!(h.source(), "Café\r\n");
    h.key("enter");
    assert_eq!(h.source(), "恢复权限");
    h.act(&format!("open:{}", root.join("x".repeat(270)).display()));
    dialog(h, "open-failed");
    h.key("escape");
    assert_eq!(h.source(), "恢复权限");
    h.pass("open_permission_denied_retries_after_repair_and_rejects_oversize_name");
    close(h, previous);
    Ok(())
}

fn session(h: &mut Harness, home: &Path) -> anyhow::Result<()> {
    use milktown::{
        editor::{Runtime, restore_session, save_session},
        storage,
    };
    let existing = h.win;
    let folder = home.join("恢复会话");
    fs::create_dir(&folder)?;
    let manuscript = folder.join("会话.md");
    fs::write(&manuscript, "# 月色\n\n原文")?;
    h.cx.update(|app| app.global_mut::<Runtime>().prefs.set("launch", "Restore"));
    open(h, Start::Settings, 720.)?;
    let settings = h.win;
    open(h, Start::Path(manuscript.clone()), 360.)?;
    h.act("source");
    h.key("cmd-down");
    h.key("cmd-shift-up");
    assert_eq!(h.selected(), "# 月色\n\n原文");
    h.act("search");
    h.text("只在此次出现的搜索词");
    h.apply(|_, w, _| w.activate_window());
    h.cx.update(save_session)?;
    let path = storage::root().join("Session.json");
    let saved = fs::read_to_string(&path)?;
    assert!(!saved.contains("月色") && !saved.contains("只在此次出现的搜索词"));
    close(h, settings);
    close(h, existing);
    h.win = new_window(h, |h| {
        assert!(h.cx.update(|app| restore_session(app, Default::default())));
        h.draw();
    });
    h.draw();
    assert_eq!(h.cx.update(|app| app.active_window()), Some(h.win.into()));
    assert_eq!(h.source(), "# 月色\n\n原文");
    assert_eq!(h.selected(), "# 月色\n\n原文");
    h.click_button(90., 108., false, gpui::MouseButton::Right);
    h.key("escape");
    h.act("side-copy");
    assert_eq!(mac::call("paste", json!({}))["text"], json!(&manuscript));
    h.act("goto:0");
    h.text("!");
    assert_eq!(h.source(), "!# 月色\n\n原文");
    h.key("cmd-z");
    h.pass("session_restores_active_source_selection_and_file_tree_without_query_or_document_text");
    close(h, existing);
    h.cx.update(|app| app.global_mut::<Runtime>().prefs.set("recent", false));
    h.cx.update(save_session)?;
    assert!(!path.exists());
    assert!(!h.cx.update(|app| restore_session(app, Default::default())));
    assert_eq!(fs::read_to_string(&manuscript)?, "# 月色\n\n原文");
    h.pass("disabling_recent_history_removes_session_and_prevents_restore");
    Ok(())
}

fn monitor(h: &mut Harness, home: &Path) -> anyhow::Result<()> {
    use milktown::storage;
    use std::{os::unix::fs::PermissionsExt, time::Duration};

    // File watching uses a 700ms monotonic interval, independent of GPUI's clock.
    let poll = |h: &mut Harness| {
        std::thread::sleep(Duration::from_millis(725));
        h.apply(|ed, w, cx| ed.tick(w, cx));
        h.draw();
    };
    let previous = h.win;
    let file = home.join("监控.md");
    fs::write(&file, "初稿")?;
    open(h, Start::Path(file.clone()), 960.)?;
    fs::write(&file, "第二次写入")?;
    poll(h);
    assert_eq!(h.source(), "第二次写入");
    h.key("cmd-down");
    h.text("，编辑中");
    fs::write(&file, "第三次写入，外部修改")?;
    poll(h);
    dialog(h, "conflict");
    h.key("escape");
    assert_eq!(h.source(), "第二次写入，编辑中");
    assert_eq!(fs::read_to_string(&file)?, "第三次写入，外部修改");
    h.act("reload");
    h.act("secondary");
    assert_eq!(h.source(), "第三次写入，外部修改");
    h.pass("watcher_reloads_clean_buffer_and_protects_unsaved_edits_after_external_write");

    h.act("set:recovery:true");
    let recovery = home.join("Recovery");
    fs::create_dir_all(&recovery)?;
    let permissions = fs::metadata(&recovery)?.permissions();
    fs::set_permissions(&recovery, fs::Permissions::from_mode(0o500))?;
    h.key("cmd-down");
    h.text("，草稿");
    let draft = "第三次写入，外部修改，草稿";
    // recoveries() deliberately hides drafts belonging to this live process.
    let recorded = || {
        fs::read_dir(&recovery)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter_map(|path| storage::read_json::<storage::Recovery>(&path))
            .find(|r| r.text == draft)
    };
    poll(h);
    assert!(recorded().is_none());
    h.act("rename");
    h.key("cmd-a");
    h.text("改名保存.md");
    h.key("enter");
    let renamed = home.join("改名保存.md");
    assert!(renamed.is_file() && !file.exists());
    let trash = home.join("本地回收.md");
    fs::rename(&renamed, &trash)?;
    h.apply(|ed, w, cx| ed.did_trash(&renamed, Some(&trash), w, cx));
    h.act("side-undo");
    assert_eq!(fs::read_to_string(&renamed)?, "第三次写入，外部修改");
    assert_eq!(h.source(), draft);
    fs::set_permissions(&recovery, permissions)?;
    poll(h);
    assert_eq!(recorded().unwrap().path.as_ref(), Some(&renamed));
    assert!(!storage::recoveries().iter().any(|(_, r)| r.text == draft));
    h.key("cmd-s");
    assert_eq!(fs::read_to_string(&renamed)?, draft);
    assert!(recorded().is_none());
    close(h, previous);
    h.pass("recovery_retries_after_permissions_return_and_keeps_renamed_restored_draft");
    Ok(())
}
