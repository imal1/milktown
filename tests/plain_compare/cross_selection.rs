use super::*;
use gpui::{MouseMoveEvent, Pixels, Point};

fn drag_to(h: &mut Harness, from: Point<Pixels>, to: Point<Pixels>, ticks: usize) {
    h.cx.update_window(h.win.into(), |_, w, cx| {
        w.dispatch_event(
            PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Left,
                position: from,
                click_count: 1,
                ..Default::default()
            }),
            cx,
        );
        w.dispatch_event(
            PlatformInput::MouseMove(MouseMoveEvent {
                position: to,
                pressed_button: Some(MouseButton::Left),
                ..Default::default()
            }),
            cx,
        );
    })
    .unwrap();
    h.draw();
    for _ in 0..ticks {
        h.apply(|ed, w, cx| ed.tick(w, cx));
        h.draw();
    }
    if ticks > 0 {
        assert!(
            h.apply(|ed, _, _| !ed.disabled("copy")),
            "no selection while held"
        );
    }
    h.cx.update_window(h.win.into(), |_, w, cx| {
        w.dispatch_event(
            PlatformInput::MouseUp(MouseUpEvent {
                button: MouseButton::Left,
                position: to,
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
    let before = "开头  \n\n# 标题\r\n";
    let after = "接下来的段落";
    let text = format!("{before}{after}");
    open(h, Start::Text(text.clone()))?;
    h.key("cmd-alt-/");
    let gap = h.apply(|ed, _, _| {
        let (_, source) = ed.plain_pages().unwrap();
        let title = source.screen(source.page.caret(before.find('#').unwrap()));
        let next = source.screen(source.page.caret(before.len()));
        assert!(title.bottom() < next.y);
        point(px(next.x + 45.), px((title.bottom() + next.y) / 2.))
    });
    let first = selection::source_point(h, 0);
    drag_to(h, gap, first, 0);
    assert!(h.apply(|ed, _, _| ed.disabled("copy")));
    for (from, expected) in [(0, before), (text.len(), after)] {
        let start = selection::source_point(h, from);
        mac::clipboard("保留", None);
        drag_to(h, start, gap, 0);
        h.key("cmd-c");
        assert_eq!(mac::call("paste", json!({}))["text"], expected);
    }
    h.pass("plain_compare_drag_into_alignment_space_stops_between_blocks_both_ways");
    // A short document cannot scroll. The selection should still extend
    // while held outside the window, and also on a release before any tick.
    for ticks in [0, 1] {
        mac::clipboard("保留", None);
        drag_to(h, first, point(first.x, px(740.)), ticks);
        h.key("cmd-c");
        assert_eq!(mac::call("paste", json!({}))["text"], text);
        h.click(f32::from(first.x), f32::from(first.y), false);
        assert!(h.apply(|ed, _, _| ed.disabled("copy")));
    }
    h.key("escape");
    assert_eq!(h.source(), text);
    h.pass("plain_compare_fast_drag_released_outside_window_stops_at_document_end");

    let text = format!("起点\n\n{}终点  \r\n", "段落  \r\n\n".repeat(14));
    open(h, Start::Text(text.clone()))?;
    h.key("cmd-alt-/");
    for (from, to, down) in [(0, text.len(), true), (text.len(), 0, false)] {
        let start = selection::source_point(h, from);
        let edge = h.apply(|ed, _, _| {
            let (_, source) = ed.plain_pages().unwrap();
            assert!(!source.screen(source.page.caret(to)).intersects(source.area));
            let y = if down {
                source.area.bottom() - 1.
            } else {
                // A fast upward drag can leave the window between events.
                -8.
            };
            point(start.x, px(y))
        });
        mac::clipboard("保留", None);
        drag_to(h, start, edge, 96);
        selection::source_point(h, to);
        h.key("cmd-c");
        assert_eq!(mac::call("paste", json!({}))["text"], text);
    }
    h.key("escape");
    assert_eq!(h.source(), text);
    h.pass("plain_compare_drag_at_viewport_edges_extends_through_real_final_line_ending");

    let prefix = "前缀";
    let expected = "正文  \r\n\n\r\n# 标题\n- 条目\t \r\n  + 嵌套项  \n\n| 甲 | 乙 |\r\n| --- | --- |\n| 🍃 | 内容";
    let suffix = format!("结尾 |\n\n{}", "远处的正文\n\n".repeat(24));
    let text = format!("{prefix}{expected}{suffix}");
    let path = home.join("跨块复制.md");
    fs::write(&path, &text)?;
    open(h, Start::Path(path.clone()))?;
    h.act("set:autoSave:false");
    h.key("shift-right");
    h.key("shift-right");
    assert_eq!(h.selected(), prefix);
    h.key("cmd-alt-/");
    let blank = text.find("\n\r\n#").unwrap();
    selection::drag(h, blank, blank + 3);
    h.key("cmd-c");
    assert_eq!(mac::call("paste", json!({}))["text"], "\n\r\n");
    let start = prefix.len();
    let end = start + expected.len();
    for (from, to, x) in [(start, end, 210.), (end, start, 730.)] {
        selection::drag(h, from, to);
        mac::clipboard("保留", None);
        h.key("cmd-x");
        h.key("cmd-v");
        h.text("输入");
        assert_eq!(mac::call("paste", json!({}))["text"], "保留");
        scroll(h, x, 250., 5000.);
        h.apply(|ed, _, _| {
            let (_, source) = ed.plain_pages().unwrap();
            assert!(source.screen(source.page.caret(end)).bottom() < source.area.y);
        });
        h.key("cmd-c");
        assert_eq!(mac::call("paste", json!({}))["text"], expected);
        assert!(h.apply(|ed, _, _| ed.plain_pages().is_some() && !ed.doc.dirty()));
        assert_eq!(h.selected(), prefix);
        assert_eq!(h.source(), text);
        scroll(h, x, 250., -5000.);
    }
    h.key("escape");
    assert_eq!(h.selected(), prefix);
    h.text("修改");
    assert_eq!(h.source(), format!("修改{expected}{suffix}"));
    assert_eq!(fs::read(path)?, text.as_bytes());
    open(h, Start::Blank)?;
    h.key("cmd-/");
    h.key("cmd-v");
    assert_eq!(h.source(), expected);
    h.pass("plain_compare_copies_mixed_endings_lists_and_tables_both_ways_after_scrolling_away");
    Ok(())
}
