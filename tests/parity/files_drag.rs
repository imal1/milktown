use super::{Harness, Start, close, hover, mac, open};
use gpui::{
    ExternalPaths, FileDropEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    PlatformInput, point, px,
};
use milktown::storage;
use serde_json::json;
use std::{fs, path::Path};

fn drop_file(h: &mut Harness, path: &Path, x: f32, y: f32) -> anyhow::Result<()> {
    let position = point(px(x), px(y));
    h.cx.update_window(h.win.into(), |_, w, cx| {
        for event in [
            FileDropEvent::Entered {
                position,
                paths: ExternalPaths([path.to_owned()].into_iter().collect()),
            },
            FileDropEvent::Pending { position },
            FileDropEvent::Submit { position },
        ] {
            w.dispatch_event(PlatformInput::FileDrop(event), cx);
        }
    })?;
    h.draw();
    Ok(())
}

pub(super) fn exercise(h: &mut Harness, home: &Path) -> anyhow::Result<()> {
    let previous = h.win;
    let root = home.join("拖动");
    fs::create_dir(&root)?;
    let original = root.join("a.md");
    fs::write(&original, "原始内容")?;
    open(h, Start::Path(original.clone()), 960.)?;
    h.act("reveal-tree");
    storage::clear_recent(true)?;
    for i in 0..13 {
        let path = home.join(format!("目标-{i}/Drafts"));
        fs::create_dir_all(&path)?;
        storage::remember(&path, true);
    }
    h.key("cmd-ctrl-3");
    h.key("home");
    h.key("cmd-c");
    assert_eq!(mac::call("paste-file-list", json!({})), json!([&original]));
    assert_eq!(storage::recent_and_pinned().len(), 13);
    h.act("side-copy-menu");
    h.key("enter");
    assert_eq!(
        fs::read_to_string(home.join("目标-12/Drafts/a.md"))?,
        "原始内容"
    );
    assert!(!home.join("目标-11/Drafts/a.md").exists());
    storage::clear_recent(true)?;
    h.pass("copy_destination_menu_distinguishes_recent_folders_with_the_same_basename");

    let first = home.join("sample.md");
    let second = home.join("outside.md");
    fs::write(&first, "第一个")?;
    fs::write(&second, "第二个")?;
    drop_file(h, &original, 80., 105.)?;
    drop_file(h, &first, 80., 105.)?;
    drop_file(h, &second, 80., 360.)?;
    assert_eq!(fs::read_to_string(root.join("sample.md"))?, "第一个");
    assert_eq!(fs::read_to_string(root.join("outside.md"))?, "第二个");
    assert_eq!(fs::read_dir(&root)?.count(), 3);
    assert!(first.exists() && second.exists());
    assert_eq!(h.source(), "原始内容");
    h.pass("tree_file_row_and_empty_space_copy_external_files_to_their_parent_once");

    h.act("set:relative:true");
    h.act("set:dotSlash:false");
    // A drag started in the writer can finish after the sidebar has disappeared.
    drag_back(h, true)?;
    assert!(h.apply(|ed, _, _| ed.plain_pages().is_some()));
    h.key("escape");
    assert_eq!(h.source(), "原始内容");
    assert!(!h.apply(|ed, _, _| ed.doc.dirty()));
    assert_eq!(fs::read_to_string(root.join("outside.md"))?, "第二个");
    h.pass("plain_compare_rejects_a_sidebar_drag_started_before_entering_comparison");

    drag_back(h, false)?;
    assert!(
        h.source().contains("[outside.md](outside.md)"),
        "{}",
        h.source()
    );
    h.click(560., 84., false);
    h.key("cmd-z");
    assert_eq!(h.source(), "原始内容");
    assert_eq!(fs::read_to_string(root.join("outside.md"))?, "第二个");
    h.pass("sidebar_drag_back_inside_headless_window_inserts_an_undoable_link");

    h.act("set:dropFile:Open");
    drop_file(h, &first, 610., 160.)?;
    assert_eq!(h.source(), "第一个");
    h.act("set:dropFile:Import");
    drop_file(h, &second, 610., 160.)?;
    assert_eq!(h.source(), "第二个");
    h.act("set:dropFolder:Open");
    drop_file(h, &root, 610., 160.)?;
    h.key("cmd-ctrl-3");
    h.key("home");
    h.key("cmd-c");
    assert_eq!(mac::call("paste-file-list", json!({})), json!([&original]));
    assert_eq!(h.source(), "第二个");
    assert_eq!(fs::read_to_string(&first)?, "第一个");
    assert_eq!(fs::read_to_string(&second)?, "第二个");
    h.pass("body_file_and_folder_drops_obey_open_import_and_preserve_the_document");
    close(h, previous);
    Ok(())
}

fn drag_back(h: &mut Harness, compare_before_drop: bool) -> anyhow::Result<()> {
    hover(h, 83., 135.);
    let button = MouseButton::Left;
    let modifiers = gpui::Modifiers::default();
    let destination = point(px(575.), px(88.));
    let moving = |position| {
        PlatformInput::MouseMove(MouseMoveEvent {
            position,
            pressed_button: Some(button),
            modifiers,
        })
    };
    for event in [
        PlatformInput::MouseDown(MouseDownEvent {
            button,
            position: point(px(83.), px(135.)),
            modifiers,
            click_count: 1,
            first_mouse: false,
        }),
        moving(point(px(115.), px(135.))),
        moving(point(px(-2.), px(135.))),
        moving(destination),
        PlatformInput::MouseUp(MouseUpEvent {
            button,
            position: destination,
            modifiers,
            click_count: 1,
        }),
    ] {
        if compare_before_drop && matches!(event, PlatformInput::MouseUp(_)) {
            h.key("cmd-alt-/");
        }
        h.cx.update_window(h.win.into(), |_, w, cx| w.dispatch_event(event, cx))?;
        h.draw();
    }
    Ok(())
}
