use super::{Harness, Start, close, dialog, mac, open, pick};
use serde_json::json;
use std::{fs, path::Path};

fn relocate(h: &mut Harness, old: &Path, target: &Path) {
    h.apply(|ed, w, cx| ed.relocate(old, target, w, cx));
    h.draw();
}

pub(super) fn exercise(h: &mut Harness, home: &Path) -> anyhow::Result<()> {
    let root = home.join("重定位");
    let archive = root.join("归档");
    fs::create_dir_all(&archive)?;
    links(h, &root, &archive)?;
    attached(h, &root, &archive)?;
    pending(h, &root)?;
    removed(h, &root)?;
    undo_after_removal(h, &root, &archive)?;
    Ok(())
}

fn links(h: &mut Harness, root: &Path, archive: &Path) -> anyhow::Result<()> {
    let previous = h.win;
    let source = root.join("old.md");
    let dest = archive.join("new draft.md");
    let body = concat!(
        "---\ntitle: Test\n---\n\n",
        "[自引](./old.md#title) [本地](sibling.md?lang=en#top) [外部](https://example.invalid/a)\n\n",
        "[文内](#title) [缺少](missing.md) <a href=\"sibling.md\">阅读</a>\n\n",
        "`<a href=\"sibling.md\">` <span title=\"sibling.md\">说明</span>\n\n",
        "破损标签 <img alt=未闭合\n\n",
        "```md\n[示例](old.md)\n```\n"
    );
    fs::write(&source, body)?;
    fs::write(root.join("sibling.md"), "保留")?;
    open(h, Start::Path(source.clone()), 960.)?;
    h.act("set:imageFolder:Shared");
    let writer = h.win;
    open(h, Start::Path(root.to_owned()), 960.)?;
    let browser = h.win;
    relocate(h, &source, &dest);
    h.win = writer;
    h.draw();
    dialog(h, "relocate-document");
    h.act("secondary");
    assert_eq!(h.source(), body);
    assert_eq!(fs::read_to_string(&dest)?, body);
    assert!(!source.exists());
    h.act("side-undo");
    assert_eq!(fs::read_to_string(&source)?, body);
    assert!(!dest.exists());
    h.pass("moving_from_another_window_routes_confirmation_to_owner_and_can_leave_links_alone");

    pick(h, "move", &[&dest]);
    dialog(h, "relocate-document");
    h.key("enter");
    let expected = body
        .replacen("./old.md#title", "./new%20draft.md#title", 1)
        .replace("(sibling.md?", "(../sibling.md?")
        .replacen("href=\"sibling.md\"", "href=\"../sibling.md\"", 1);
    assert_eq!(h.source(), expected);
    assert_eq!(fs::read_to_string(&dest)?, body);
    h.act("source");
    h.act("goto:0");
    h.text("后续修改\n");
    h.act("side-undo");
    assert!(dest.exists() && !source.exists());
    assert_eq!(h.source(), format!("后续修改\n{expected}"));
    h.key("cmd-z");
    h.win = browser;
    h.act("side-undo");
    h.win = writer;
    h.draw();
    assert_eq!(h.source(), body);
    assert_eq!(fs::read_to_string(&source)?, body);
    assert!(!dest.exists());
    h.key("cmd-s");
    h.pass("move_updates_only_real_markdown_and_html_links_and_rejects_undo_after_further_edits");

    pick(h, "move", &[&dest]);
    dialog(h, "relocate-document");
    fs::write(&source, "其他程序")?;
    h.key("enter");
    assert!(!dest.exists());
    assert_eq!(fs::read_to_string(&source)?, "其他程序");
    assert_eq!(h.source(), body);
    relocate(h, &source, &dest);
    dialog(h, "conflict");
    h.key("escape");
    h.act("reload");
    assert_eq!(h.source(), "其他程序");
    h.pass("external_change_during_move_confirmation_cancels_relocation_without_overwrite");
    close(h, browser);
    close(h, previous);
    Ok(())
}

fn attached(h: &mut Harness, root: &Path, archive: &Path) -> anyhow::Result<()> {
    let previous = h.win;
    let original = root.join("book.md");
    let dest = archive.join("guide.md");
    let assets = root.join("book.assets");
    let conflict = archive.join("guide.assets");
    fs::create_dir(&assets)?;
    fs::write(assets.join("notes.md"), "旧附件")?;
    let body = "[详情](book.assets/notes.md)";
    fs::write(&original, body)?;
    open(h, Start::Path(original.clone()), 960.)?;
    h.act("set:images:Document");
    relocate(h, &original, &dest);
    dialog(h, "relocate-document");
    fs::create_dir(&conflict)?;
    fs::write(conflict.join("notes.md"), "新附件")?;
    h.key("enter");
    assert_eq!(fs::read_to_string(assets.join("notes.md"))?, "旧附件");
    assert_eq!(fs::read_to_string(conflict.join("notes.md"))?, "新附件");
    assert!(original.exists() && !dest.exists());
    assert_eq!(h.source(), body);
    h.pass("asset_directory_created_during_move_confirmation_is_never_merged_or_replaced");

    relocate(h, &original, &dest);
    dialog(h, "relocate-document");
    h.key("enter");
    assert_eq!(h.source(), "[详情](../book.assets/notes.md)");
    h.key("cmd-s");
    close(h, previous);
    h.act("side-undo");
    assert!(dest.is_file() && !original.exists());
    open(h, Start::Path(dest.clone()), 960.)?;
    h.act("side-undo");
    assert_eq!(h.source(), body);
    h.key("cmd-s");
    assert_eq!(fs::read_to_string(&original)?, body);
    assert_eq!(fs::read_to_string(conflict.join("notes.md"))?, "新附件");
    h.pass("undo_with_link_rewrites_requires_the_moved_file_open_and_keeps_shared_assets");

    let trash = archive.join("临时回收.md");
    fs::rename(&original, &trash)?;
    h.apply(|ed, w, cx| ed.did_trash(&original, Some(&trash), w, cx));
    h.act("side-undo");
    assert_eq!(fs::read_to_string(&original)?, body);
    assert!(!trash.exists());
    close(h, previous);
    h.pass("undo_simulated_trash_restores_clean_document_without_save_prompt");
    Ok(())
}

fn pending(h: &mut Harness, root: &Path) -> anyhow::Result<()> {
    let previous = h.win;
    let source = root.join("link.md");
    let target = root.join("target.md");
    let renamed = root.join("renamed.md");
    fs::write(&source, "草稿")?;
    fs::write(&target, "# Title\n\n# Destination\n\n目标")?;
    open(h, Start::Path(source.clone()), 960.)?;
    let writer = h.win;
    h.key("cmd-a");
    h.text("[jump](target.md#destination)");
    h.act("goto:2");
    h.act("open-link");
    dialog(h, "pending");
    open(h, Start::Path(root.to_owned()), 960.)?;
    let browser = h.win;
    relocate(h, &target, &renamed);
    h.win = writer;
    h.act("secondary");
    h.key("cmd-d");
    assert_eq!(h.selected(), "Destination");
    h.key("cmd-alt-p");
    assert_eq!(mac::call("paste", json!({}))["text"], json!(&renamed));
    assert_eq!(fs::read_to_string(&source)?, "草稿");
    h.pass("pending_anchor_jump_follows_target_renamed_in_another_window");
    h.win = browser;
    relocate(h, &source, &renamed);
    assert_eq!(fs::read_to_string(&source)?, "草稿");
    h.win = writer;
    close(h, browser);

    let occupied = root.join("occupied.md");
    fs::write(&occupied, "占用")?;
    relocate(h, &renamed, &occupied);
    assert_eq!(fs::read_to_string(&occupied)?, "占用");
    assert!(renamed.exists());
    relocate(h, &renamed, &renamed);
    relocate(h, &renamed, &root.join("absent/renamed.md"));
    assert_eq!(
        fs::read_to_string(&renamed)?,
        "# Title\n\n# Destination\n\n目标"
    );
    relocate(h, &renamed, &source);
    assert_eq!(fs::read_to_string(&source)?, "草稿");
    h.pass("rename_collision_same_name_and_missing_parent_leave_both_documents_intact");
    close(h, previous);
    Ok(())
}

fn removed(h: &mut Harness, root: &Path) -> anyhow::Result<()> {
    let previous = h.win;
    let source = root.join("anchors.md");
    let target = root.join("chapter.md");
    let sub = root.join("volume");
    let first = sub.join("first.md");
    fs::create_dir(&sub)?;
    fs::write(&first, "章节")?;
    let original = "[jump](chapter.md#start)";
    fs::write(&source, original)?;
    fs::write(&target, "# Start")?;
    open(h, Start::Path(source.clone()), 960.)?;
    let writer = h.win;
    h.key("cmd-down");
    h.text("草稿");
    h.act("goto:2");
    h.act("open-link");
    dialog(h, "pending");
    open(h, Start::Path(root.to_owned()), 960.)?;
    let browser = h.win;
    fs::remove_file(&target)?;
    h.apply(|ed, w, cx| ed.did_trash(&target, None, w, cx));
    h.draw();
    h.win = writer;
    h.act("secondary");
    assert_eq!(h.source(), format!("{original}草稿"));
    assert_eq!(fs::read_to_string(&source)?, original);
    assert!(!target.exists());
    h.pass("deleted_pending_link_target_cancels_jump_without_discarding_the_draft");

    for url in ["#unknown", "missing.pdf", "unsupported:invalid", "volume"] {
        let link = format!("[link]({url})");
        h.key("cmd-a");
        h.text(&link);
        h.act("goto:2");
        h.act("open-link");
        assert_eq!(h.source(), link);
        assert!(h.apply(|ed, _, _| ed.active_dialog().is_none()));
    }
    h.key("cmd-ctrl-3");
    h.key("home");
    h.key("cmd-c");
    assert_eq!(mac::call("paste-file-list", json!({})), json!([&first]));
    h.key("cmd-w");
    h.apply(|ed, w, cx| ed.command("secondary", w, cx));
    h.win = browser;
    close(h, previous);
    assert!(!root.join("missing.pdf").exists());
    assert_eq!(fs::read_to_string(&source)?, original);
    h.pass("unknown_anchors_and_unsupported_urls_leave_draft_intact_and_directory_opens_in_tree");
    Ok(())
}

fn undo_after_removal(h: &mut Harness, root: &Path, archive: &Path) -> anyhow::Result<()> {
    let previous = h.win;
    let parent = root.join("分卷");
    fs::create_dir(&parent)?;
    let source = parent.join("text.md");
    let dest = archive.join("new.md");
    let assets = parent.join("text.assets");
    let moved_assets = archive.join("new.assets");
    fs::create_dir(&assets)?;
    fs::write(assets.join("appendix.md"), "附录")?;
    let body = "[附件](text.assets/appendix.md)";
    fs::write(&source, body)?;
    open(h, Start::Path(source.clone()), 960.)?;
    h.act("set:images:Document");
    relocate(h, &source, &dest);
    dialog(h, "relocate-document");
    h.key("enter");
    fs::remove_dir(&parent)?;
    h.act("side-undo");
    assert!(!parent.exists() && dest.exists());
    assert_eq!(
        fs::read_to_string(moved_assets.join("appendix.md"))?,
        "附录"
    );
    assert_eq!(h.source(), "[附件](new.assets/appendix.md)");
    fs::create_dir(&parent)?;
    h.act("side-undo");
    assert_eq!(h.source(), body);
    assert!(source.exists() && !dest.exists() && assets.is_dir());
    h.key("cmd-s");
    h.pass("undo_moving_document_and_assets_can_retry_after_original_parent_is_restored");

    let shared = root.join("共享");
    fs::rename(&assets, &shared)?;
    std::os::unix::fs::symlink(&shared, &assets)?;
    relocate(h, &source, &dest);
    dialog(h, "relocate-document");
    h.key("enter");
    assert!(assets.is_symlink() && !moved_assets.exists());
    assert_eq!(fs::read_to_string(shared.join("appendix.md"))?, "附录");
    h.act("side-undo");
    assert_eq!(h.source(), body);
    h.key("cmd-s");
    fs::remove_file(&assets)?;
    h.act("set:images:Copy");
    h.act("set:imageFolder:../${filename}.assets");
    relocate(h, &source, &dest);
    fs::remove_dir(&parent)?;
    h.act("side-undo");
    assert_eq!(fs::read_to_string(&dest)?, body);
    assert!(!source.exists());
    fs::create_dir(&parent)?;
    h.act("side-undo");
    assert_eq!(fs::read_to_string(&source)?, body);
    assert!(!dest.exists());
    close(h, previous);
    h.pass("document_move_leaves_symlinked_assets_alone_and_can_retry_a_failed_undo");
    Ok(())
}
