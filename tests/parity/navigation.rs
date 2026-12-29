use super::{Editor, Harness, Start, mac};
use gpui::{
    AppContext, EntityInputHandler, ExternalPaths, FileDropEvent, MouseButton, PlatformInput,
    point, px, size,
};
use serde_json::json;
use std::{fs, path::Path};

pub(super) fn exercise(h: &mut Harness, home: &Path) -> anyhow::Result<()> {
    let previous = h.win;
    let root = home.join("窗口菜单");
    fs::create_dir_all(&root)?;
    let path = root.join("文稿.md");
    const ORIGINAL: &str = "alpha beta\n\n第二段";
    fs::write(&path, ORIGINAL)?;
    let path = path.canonicalize()?;
    h.win = h.cx.open_window(size(px(960.), px(700.)), |w, app| {
        app.new(|cx| Editor::new(Start::Path(path.clone()), w, cx))
    })?;
    h.draw();
    assert_eq!(h.source(), ORIGINAL);
    h.click_button(480., 14., false, MouseButton::Right);
    h.key("down");
    h.key("escape");
    h.key("cmd-alt-p");
    assert_eq!(
        mac::call("paste", json!({}))["text"],
        path.to_string_lossy().as_ref()
    );
    h.act("title-options");
    h.key("up");
    h.key("enter");
    h.apply(|ed, _, _| assert_eq!(ed.active_dialog().unwrap().1, "文稿.md"));
    h.key("cmd-w");
    assert_eq!(h.source(), ORIGINAL);
    h.pass("title_ancestors_copy_absolute_path_and_close_properties_not_document");

    h.key("cmd-up");
    h.key("cmd-d");
    h.key("f8");
    h.key("escape");
    assert_eq!(h.selected(), "alpha");
    h.act("statistics");
    h.click(360., 150., false);
    assert_eq!(h.selected(), "alpha");
    h.key("cmd-shift-o");
    h.text("文稿");
    h.scroll_settings(28.);
    h.key("down");
    h.key("up");
    h.key("escape");
    assert_eq!(h.selected(), "alpha");
    h.pass("escape_closes_focus_statistics_and_quick_open_before_selection");

    h.act("set:locale:English");
    h.act("reveal-tree");
    for (action, title) in [
        ("rename", "Rename"),
        ("root-new", "New File"),
        ("new-folder", "New Folder"),
    ] {
        h.act(action);
        h.apply(|ed, _, _| assert_eq!(ed.active_dialog().unwrap().1, title));
        h.text("取消修改");
        h.key("escape");
        assert_eq!(fs::read_dir(&root)?.count(), 1);
        assert_eq!(fs::read_to_string(&path)?, ORIGINAL);
    }
    h.pass("cancel_rename_new_file_and_new_folder_prompts_keep_original_path");
    h.act("root-refresh");
    for key in ["cmd-ctrl-3", "cmd-ctrl-2"] {
        h.key(key);
        h.apply(|ed, w, cx| {
            assert_eq!(ed.text_length_utf16(w, cx), Some(0));
            let mut actual = None;
            assert_eq!(
                ed.text_for_range(0..2, &mut actual, w, cx).as_deref(),
                Some("")
            );
            assert_eq!(actual, Some(0..0));
            ed.set_selected_text_range(1..2, w, cx);
            assert_eq!(ed.selected_text_range(false, w, cx).unwrap().range, 0..0);
            ed.replace_and_mark_text_in_range(None, "wen", Some(3..3), w, cx);
            assert_eq!(ed.marked_text_range(w, cx), Some(0..3));
        });
        h.text("文");
        h.apply(|ed, w, cx| {
            assert_eq!(
                ed.text_for_range(0..1, &mut None, w, cx).as_deref(),
                Some("文")
            );
        });
        h.key("escape");
        assert_eq!(h.selected(), "alpha");
    }
    h.act("reveal-articles");
    h.act("side-filter");
    h.text("临时筛选");
    h.act("side-clear");
    h.click_button(80., 96., false, MouseButton::Right);
    h.key("escape");
    h.act("sort-menu");
    h.key("down");
    h.key("escape");
    h.act("sidebar");
    h.text("甲");
    assert_eq!(h.source(), "甲 beta\n\n第二段");
    h.key("cmd-z");
    assert_eq!(h.source(), ORIGINAL);
    h.pass("tree_and_article_filter_ime_keep_editor_selection_and_undo_isolated");

    for pref in [
        "set:relative:true",
        "set:dotSlash:false",
        "set:dropFile:Link",
        "set:dropImport:Link",
        "set:dropFolder:Link",
    ] {
        h.act(pref);
    }
    for (name, expected) in [
        ("note.md", "[note.md](note.md)"),
        ("guide.rtf", "[guide.rtf](guide.rtf)"),
        ("plan#1.pdf", "[plan#1.pdf](plan%231.pdf)"),
        ("子目录", "[子目录](子目录)"),
    ] {
        let file = root.join(name);
        if file.extension().is_some() {
            fs::write(&file, "fixture")?;
        } else {
            fs::create_dir(&file)?;
        }
        let position = point(px(490.), px(85.));
        h.cx.update_window(h.win.into(), |_, w, cx| {
            for event in [
                FileDropEvent::Entered {
                    position,
                    paths: ExternalPaths([file.clone()].into_iter().collect()),
                },
                FileDropEvent::Pending { position },
                FileDropEvent::Submit { position },
            ] {
                w.dispatch_event(PlatformInput::FileDrop(event), cx);
            }
        })?;
        h.draw();
        assert_eq!(
            h.source().replacen(expected, "", 1),
            ORIGINAL,
            "{name} {:?}",
            h.source()
        );
        assert!(h.source().contains(expected));
        h.key("cmd-z");
        assert_eq!(h.source(), ORIGINAL);
    }
    assert_eq!(fs::read_to_string(path)?, ORIGINAL);
    h.pass("drop_markdown_importable_document_attachment_and_folder_as_relative_links");
    h.apply(|ed, w, cx| ed.command("close", w, cx));
    h.win = previous;
    Ok(())
}
