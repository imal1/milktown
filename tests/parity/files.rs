//! Files created by the editor stay below the harness's temporary support directory.
use super::files_picker::pick;
use super::{Editor, Harness, Start, px, size};
use gpui::AppContext;
use std::{fs, path::Path};

pub(super) fn exercise(h: &mut Harness, home: &Path) -> anyhow::Result<()> {
    let previous = h.win;
    let root = home.canonicalize()?.join("文件操作");
    fs::create_dir(&root)?;
    let first = root.join("原稿.md");
    fs::write(&first, "第一稿")?;
    h.win = h.cx.open_window(size(px(960.), px(700.)), |w, app| {
        app.new(|cx| Editor::new(Start::Path(first.clone()), w, cx))
    })?;
    h.draw();
    h.act("set:locale:English");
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
    assert_eq!(
        super::mac::call("paste-file-list", serde_json::json!({})),
        serde_json::json!([&other])
    );
    assert_eq!(h.source(), "新内容，追加");
    h.pass("open_panel_accepts_folder_and_preserves_the_current_document");
    h.apply(|ed, w, cx| ed.command("close", w, cx));
    h.win = previous;
    Ok(())
}
