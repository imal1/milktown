use super::*;

pub(super) fn run(h: &mut Harness, home: &Path) -> anyhow::Result<()> {
    open(h, Start::Blank)?;
    h.text("# **草稿**\n\n刚输入");
    h.key("shift-left");
    h.key("shift-left");
    assert_eq!(h.selected(), "输入");
    h.key("cmd-alt-/");
    h.apply(|ed, _, _| {
        let (preview, source) = ed.plain_pages().unwrap();
        assert!(preview.area.right() <= source.area.x);
        assert_eq!(preview.page.rows[0].projection.text, "草稿");
        assert_eq!(source.page.rows[0].projection.text, "# **草稿**");
        for pane in [preview, source] {
            let line = pane.page.rows.iter().find(|row| row.logical == 2).unwrap();
            assert_eq!(line.projection.text, "刚输入");
            assert!(
                line.rect
                    .slide(pane.area.x, pane.area.y)
                    .intersects(pane.area)
            );
        }
    });
    h.text("改写");
    h.key("escape");
    assert_eq!(h.source(), "# **草稿**\n\n刚输入");
    assert_eq!(h.selected(), "输入");
    assert!(h.apply(|ed, _, _| ed.doc.sel.head < ed.doc.sel.anchor && ed.doc.dirty()));
    h.key("cmd-z");
    assert_eq!(h.source(), "");
    h.pass("plain_compare_draft_escape_preserves_reverse_selection_and_undo");
    h.key("cmd-alt-/");
    h.apply(|ed, _, _| {
        let (preview, source) = ed.plain_pages().unwrap();
        assert!(preview.page.rows[0].projection.text.is_empty());
        assert!(source.page.rows[0].projection.text.is_empty());
    });
    h.key("cmd-alt-/");
    assert!(h.apply(|ed, _, _| ed.plain_pages().is_none() && !ed.doc.dirty()));
    h.pass("plain_compare_empty_draft_round_trip_is_clean");

    let path = home.join("对照.md");
    let saved = "# **标题**\r\n\r\n已保存";
    fs::write(&path, saved)?;
    open(h, Start::Path(path.clone()))?;
    h.act("set:autoSave:false");
    h.key("cmd-down");
    h.text("，待保存");
    h.key("shift-left");
    h.key("shift-left");
    h.key("shift-left");
    assert_eq!(h.selected(), "待保存");
    h.key("cmd-alt-/");
    h.apply(|ed, _, _| {
        let (preview, source) = ed.plain_pages().unwrap();
        for pane in [preview, source] {
            assert_eq!(
                pane.page.rows.last().unwrap().projection.text,
                "已保存，待保存"
            );
        }
    });
    mac::clipboard("剪贴板", None);
    for key in [
        "cmd-x",
        "cmd-v",
        "cmd-b",
        "cmd-1",
        "cmd-z",
        "backspace",
        "cmd-s",
    ] {
        h.key(key);
        assert_eq!(h.source(), "# **标题**\r\n\r\n已保存，待保存", "{key}");
    }
    assert_eq!(mac::call("paste", json!({}))["text"], "剪贴板");
    h.key("cmd-alt-/");
    assert_eq!(h.selected(), "待保存");
    assert!(h.apply(|ed, _, _| ed.doc.dirty()));
    assert_eq!(fs::read(&path)?, saved.as_bytes());
    h.key("cmd-z");
    assert_eq!(h.source(), saved);
    assert!(!h.apply(|ed, _, _| ed.doc.dirty()));
    h.pass("plain_compare_file_ignores_edits_and_save_without_changing_undo");

    h.act("readonly");
    h.key("cmd-alt-/");
    h.apply(|ed, _, _| {
        let (preview, source) = ed.plain_pages().unwrap();
        assert_eq!(preview.page.rows[0].projection.text, "标题");
        assert_eq!(source.page.rows[0].projection.text, "# **标题**");
    });
    h.key("escape");
    h.text("仍只读");
    assert_eq!(h.source(), saved);
    assert!(!h.apply(|ed, _, _| ed.doc.dirty()));
    assert_eq!(fs::read(&path)?, saved.as_bytes());
    h.pass("plain_compare_readonly_file_shows_both_pages_and_stays_readonly");

    open(h, Start::Blank)?;
    h.text("已选文字");
    h.key("cmd-a");
    h.key("cmd-alt-/");
    h.click(205., 76., false);
    h.click(557., 62., false);
    assert!(h.apply(|ed, _, _| ed.plain_pages().is_some()));
    h.apply(|ed, w, cx| {
        ed.set_selected_text_range(0..1, w, cx);
        ed.replace_and_mark_text_in_range(None, "拼音", Some(0..2), w, cx);
        ed.unmark_text(w, cx);
    });
    h.text("不可输入");
    h.cx.update_window(h.win.into(), |_, w, cx| {
        use gpui::{ExternalPaths, FileDropEvent};
        let position = point(px(240.), px(78.));
        for event in [
            FileDropEvent::Entered {
                position,
                paths: ExternalPaths([home.join("drop.bin")].into_iter().collect()),
            },
            FileDropEvent::Pending { position },
            FileDropEvent::Submit { position },
        ] {
            w.dispatch_event(PlatformInput::FileDrop(event), cx);
        }
    })?;
    h.draw();
    h.key("escape");
    assert_eq!(h.source(), "已选文字");
    assert_eq!(h.selected(), "已选文字");
    h.text("已返回");
    assert_eq!(h.source(), "已返回");
    h.pass(
        "plain_compare_single_click_external_drop_and_composition_leave_writing_selection_intact",
    );
    // Enter before a writing frame can schedule this URL. The ordinary
    // writer allows downloads, so any connection here belongs to comparison.
    open(h, Start::Blank)?;
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0))?;
    listener.set_nonblocking(true)?;
    let image = format!("![图片](http://{}/image.png)", listener.local_addr()?);
    h.act("set:online:true");
    h.apply(|ed, w, cx| {
        ed.replace_text_in_range(None, &image, w, cx);
        ed.command("plain-compare", w, cx);
    });
    h.draw();
    for _ in 0..6 {
        h.apply(|ed, w, cx| ed.tick(w, cx));
        mac::call("pump", json!({"seconds": 0.02}));
        h.draw();
    }
    h.apply(|ed, _, _| {
        let (preview, source) = ed.plain_pages().unwrap();
        assert_eq!(source.page.rows[0].projection.text, image);
        assert!(
            preview
                .page
                .art
                .iter()
                .any(|art| matches!(art.pic, milktown::layout::Picture::Symbol("photo", _)))
        );
    });
    assert_eq!(
        listener.accept().unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
    h.key("escape");
    h.key("cmd-z");
    h.pass("plain_compare_unloaded_remote_image_is_a_placeholder_without_request");
    Ok(())
}
