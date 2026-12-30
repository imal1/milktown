use super::*;

pub(super) fn source_point(h: &mut Harness, byte: usize) -> gpui::Point<gpui::Pixels> {
    h.apply(|ed, _, _| {
        let (_, source) = ed.plain_pages().unwrap();
        let caret = source.screen(source.page.caret(byte));
        assert!(source.area.contains(caret.x, caret.y + caret.h * 0.5));
        point(px(caret.x), px(caret.y + caret.h * 0.5))
    })
}

pub(super) fn drag(h: &mut Harness, from: usize, to: usize) {
    let start = source_point(h, from);
    let end = source_point(h, to);
    h.cx.update_window(h.win.into(), |_, w, cx| {
        w.dispatch_event(
            PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Left,
                position: start,
                click_count: 1,
                ..Default::default()
            }),
            cx,
        );
        w.dispatch_event(
            PlatformInput::MouseMove(gpui::MouseMoveEvent {
                position: end,
                pressed_button: Some(MouseButton::Left),
                ..Default::default()
            }),
            cx,
        );
        w.dispatch_event(
            PlatformInput::MouseUp(MouseUpEvent {
                button: MouseButton::Left,
                position: end,
                click_count: 1,
                ..Default::default()
            }),
            cx,
        );
    })
    .unwrap();
    h.draw();
}

pub(super) fn run(h: &mut Harness, home: &Path) -> anyhow::Result<()> {
    let prefix = "开头\n\n";
    let expected = format!("  + **中文**\te\u{301}{}👩🏽‍💻", "跨视觉折行".repeat(12));
    let text = format!("{prefix}{expected}后缀");
    let path = home.join("单块复制.md");
    fs::write(&path, &text)?;
    open(h, Start::Path(path.clone()))?;
    h.key("cmd-down");
    h.key("shift-left");
    h.key("shift-left");
    assert_eq!(h.selected(), "后缀");
    let start = prefix.len();
    let end = start + expected.len();
    for (from, to, exit) in [(start, end, "escape"), (end, start, "cmd-alt-/")] {
        h.key("cmd-alt-/");
        assert!(source_point(h, start).y < source_point(h, end).y);
        mac::clipboard("保留", None);
        h.key("cmd-c");
        assert_eq!(mac::call("paste", json!({}))["text"], "保留");
        drag(h, from, to);
        h.key("cmd-c");
        assert_eq!(mac::call("paste", json!({}))["text"], expected);
        assert!(h.apply(|ed, _, _| ed.plain_pages().is_some() && !ed.disabled("copy")));
        h.key(exit);
        assert_eq!(h.selected(), "后缀");
        assert!(h.apply(|ed, _, _| ed.doc.sel.head < ed.doc.sel.anchor && !ed.doc.dirty()));
        assert_eq!(h.source(), text);
    }
    assert_eq!(fs::read(path)?, text.as_bytes());
    h.pass(
        "plain_compare_copies_wrapped_markdown_both_ways_and_restores_reverse_writing_selection",
    );

    let prefix = "之前 ";
    let selected = "e\u{301}\t👩🏽‍💻";
    open(h, Start::Text(format!("{prefix}{selected} 之后")))?;
    h.key("cmd-alt-/");
    let start = prefix.len();
    let end = start + selected.len();
    drag(h, end, start);
    let tab = start + "e\u{301}".len();
    let left = source_point(h, tab);
    let right = source_point(h, tab + 1);
    let (scale, highlight, preview) = h.apply(|ed, w, _| {
        let (pane, _) = ed.plain_pages().unwrap();
        (
            w.scale_factor(),
            ed.theme.select,
            pane.screen(pane.page.caret(start)),
        )
    });
    let shot = h.cx.capture_screenshot(h.win.into())?;
    let color = |x: f32, y: f32| {
        let [r, g, b, _] = shot.get_pixel((x * scale) as u32, (y * scale) as u32).0;
        u32::from_be_bytes([0, r, g, b])
    };
    // Sample empty space inside the tab, free of glyph antialiasing.
    let x = f32::from(left.x + right.x) * 0.5;
    let y = f32::from(left.y);
    assert_eq!(color(x, y), highlight);
    assert_ne!(color(preview.x + 1., preview.y + 1.), highlight);
    h.key("cmd-c");
    assert_eq!(mac::call("paste", json!({}))["text"], selected);
    h.click(x, y, false);
    assert!(h.apply(|ed, _, _| ed.plain_pages().is_some() && ed.disabled("copy")));
    mac::clipboard("无选区", None);
    h.key("cmd-c");
    assert_eq!(mac::call("paste", json!({}))["text"], "无选区");
    h.key("escape");
    h.pass("plain_compare_highlights_source_selection_and_click_clears_it_without_copying");
    Ok(())
}
