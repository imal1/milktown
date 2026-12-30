use super::*;
use milktown::{editor::PlainPane, layout::Picture, paint::Rect};

fn line(pane: &PlainPane, n: usize) -> Rect {
    let row = pane.page.rows.iter().find(|row| row.logical == n).unwrap();
    pane.screen(row.rect)
}

pub(super) fn run(h: &mut Harness) -> anyhow::Result<()> {
    let mut text = String::new();
    for n in 0..30 {
        text.push_str(&format!(
            "第 {n} 段\r\n- **项目 {n}**  \n  + 子项\n> 引用\n> > 内层\n\n"
        ));
    }
    open(h, Start::Text(text.clone()))?;
    h.key("cmd-alt-/");
    let mid = 90;
    let y = h.apply(|ed, _, _| line(ed.plain_pages().unwrap().0, mid).y);
    scroll(h, 200., 250., y - 28.);
    // Switching from two 480-point panes to one 480-point column must
    // reposition both pages even though their individual widths are unchanged.
    for (width, stacked) in [
        (480., true),
        (380., true),
        (960., false),
        (794., true),
        (795., false),
        (620., true),
        (1240., false),
    ] {
        resize(h, width);
        h.apply(|ed, _, _| {
            let (preview, source) = ed.plain_pages().unwrap();
            let first = line(preview, mid);
            assert!((first.y - 28.).abs() < 0.1, "width {width}, y={}", first.y);
            for (start, end, next) in [
                (mid, mid, mid + 1),
                (mid + 1, mid + 2, mid + 3),
                (mid + 3, mid + 4, mid + 6),
            ] {
                let a = line(preview, start);
                let b = line(source, start);
                assert!(a.intersects(preview.area) && b.intersects(source.area));
                if stacked {
                    assert!(
                        line(preview, end).bottom() <= b.y,
                        "overlap at {start} on {width} points, {:?} vs {b:?}",
                        line(preview, end)
                    );
                    assert!(line(source, end).bottom() <= line(preview, next).y);
                    assert_eq!(preview.area, source.area);
                    assert_eq!(preview.area.w, width);
                } else {
                    assert!((a.y - b.y).abs() < 0.1);
                    assert!(preview.area.right() <= source.area.x);
                }
            }
            let mut numbers = source.page.art.iter().filter_map(|a| match &a.pic {
                Picture::Text(s, ..) => Some((s, a.rect)),
                _ => None,
            });
            let mut lines = source.page.rows.chunk_by(|a, b| a.logical == b.logical);
            for (i, raw) in text.split('\n').enumerate() {
                let rows = lines.next().unwrap();
                let (number, rect) = numbers.next().unwrap();
                assert_eq!(number, &(i + 1).to_string());
                assert_eq!(rect.y, rows[0].rect.y);
                let shown: String = rows.iter().map(|r| r.projection.text.as_str()).collect();
                assert_eq!(shown, raw.trim_end_matches('\r'));
            }
            assert!(numbers.next().is_none() && lines.next().is_none());
        });
    }
    h.key("escape");
    assert_eq!(h.source(), text);
    h.pass("plain_compare_stacks_each_group_and_keeps_reading_order_across_repeated_resizes");

    let sample = format!(
        "# 标题\n[短文](https://example.org/{})\n\n",
        "abc/".repeat(30)
    );
    open(h, Start::Text(sample.repeat(12)))?;
    resize(h, 460.);
    h.key("cmd-alt-/");
    let (scale, bg, gutter, title, markdown, body, wrapped) = h.apply(|ed, w, _| {
        let (preview, source) = ed.plain_pages().unwrap();
        let wrap = source
            .page
            .rows
            .iter()
            .filter(|r| r.logical == 1)
            .nth(1)
            .unwrap();
        (
            w.scale_factor(),
            ed.theme.bg,
            ed.theme.block,
            line(preview, 0),
            line(source, 0),
            line(preview, 1),
            source.screen(wrap.rect),
        )
    });
    for delta in [0., wrapped.y - 27.] {
        scroll(h, 200., 250., delta);
        let shot = h.cx.capture_screenshot(h.win.into())?;
        let color = |x: f32, y: f32| {
            let [r, g, b, _] = shot.get_pixel((x * scale) as u32, (y * scale) as u32).0;
            u32::from_be_bytes([0, r, g, b])
        };
        assert_eq!(color(3., 24.), bg);
        assert_eq!(color(3., wrapped.y - delta + 10.), gutter);
        if delta == 0. {
            assert_eq!(color(3., title.y + 8.), bg);
            assert_eq!(color(3., markdown.y + 8.), gutter);
            assert_eq!(color(3., body.y + 8.), bg);
            assert_eq!(color(230., body.y + 8.), bg);
        }
    }
    h.key("escape");
    h.pass("plain_compare_narrow_gutters_cover_only_markdown_and_clip_at_the_title_bar");

    let text = format!(
        "|{}末|\n|{}\n| 空 | |\n\n表后",
        "甲|".repeat(15),
        "---|".repeat(16)
    );
    open(h, Start::Text(text.clone()))?;
    h.key("cmd-alt-/");
    resize(h, 380.);
    let (table, markdown, gap) = h.apply(|ed, _, _| {
        let (preview, source) = ed.plain_pages().unwrap();
        let body = line(source, 2);
        let after = line(source, 3);
        assert!(body.bottom() < after.y);
        (
            line(preview, 0),
            line(source, 0),
            (body.bottom() + after.y) / 2.,
        )
    });
    let pan = |h: &mut Harness, y| {
        h.cx.update_window(h.win.into(), |_, w, cx| {
            w.dispatch_event(
                PlatformInput::Scroll(gpui::ScrollEvent {
                    position: point(px(160.), px(y)),
                    delta: gpui::ScrollDelta::Pixels(point(px(-5000.), px(0.))),
                    ..Default::default()
                }),
                cx,
            );
        })
        .unwrap();
        h.draw();
    };
    for y in [markdown.y + 5., gap] {
        pan(h, y);
        assert_eq!(
            h.apply(|ed, _, _| line(ed.plain_pages().unwrap().0, 0)),
            table
        );
    }
    pan(h, table.y + 5.);
    h.apply(|ed, _, _| {
        let (preview, source) = ed.plain_pages().unwrap();
        assert!(line(preview, 0).right() < preview.area.x);
        let last = preview.page.rows.iter().rfind(|r| r.logical == 0).unwrap();
        assert!(preview.screen(last.rect).intersects(preview.area));
        assert_eq!(line(source, 0), markdown);
    });
    h.key("escape");
    assert_eq!(h.source(), text);
    h.pass("plain_compare_narrow_table_pans_only_over_preview");

    let body = "前后各一段\n\n".repeat(12);
    let selected = "# 核对 **原文**  \r\n\n```rust\n    x();  \n```\n末尾";
    let text = format!("{body}{selected}\n\n{body}");
    open(h, Start::Text(text.clone()))?;
    h.key("cmd-alt-/");
    resize(h, 480.);
    let start = body.len();
    let end = start + selected.len();
    let y = h.apply(|ed, _, _| line(ed.plain_pages().unwrap().1, 24).y);
    scroll(h, 150., 240., y - 28.);
    selection::drag(h, end, start);
    let (panel, markdown) = h.apply(|ed, _, _| {
        let (preview, source) = ed.plain_pages().unwrap();
        let code = preview
            .page
            .art
            .iter()
            .find(|a| matches!(a.pic, Picture::Panel(..)))
            .unwrap();
        (preview.screen(code.rect), line(source, 26))
    });
    assert!(panel.bottom() < markdown.y);
    // Neither the preview, the gap, nor the gutter can start a new selection.
    h.click(150., panel.y + 10., false);
    h.click(150., (panel.bottom() + markdown.y) / 2., false);
    h.click(3., markdown.y + 5., false);
    for width in [480., 960., 380., 1120., 560.] {
        resize(h, width);
        h.apply(|ed, _, _| {
            let (_, source) = ed.plain_pages().unwrap();
            let row = source.screen(source.page.caret(start));
            assert!((row.y - 28.).abs() < 0.1, "width {width}, y={}", row.y);
        });
        mac::clipboard("保留", None);
        h.key("cmd-c");
        assert_eq!(mac::call("paste", json!({}))["text"], selected);
    }
    h.key("escape");
    assert_eq!(h.source(), text);
    h.pass("plain_compare_narrow_preserves_markdown_position_and_selection_across_fences");

    // An empty fence has a visible panel but no preview text to anchor on.
    open(h, Start::Text(format!("{body}~~~\n~~~\n{body}")))?;
    h.key("cmd-alt-/");
    let panel_y = |h: &mut Harness| {
        h.apply(|ed, _, _| {
            let (preview, _) = ed.plain_pages().unwrap();
            let panel = preview
                .page
                .art
                .iter()
                .find(|a| matches!(a.pic, Picture::Panel(..)))
                .unwrap();
            preview.screen(panel.rect).y
        })
    };
    for (from, to) in [(960., 480.), (480., 960.)] {
        resize(h, from);
        scroll(h, 150., 240., -100_000.);
        let y = panel_y(h);
        scroll(h, 150., 240., y - 28.);
        resize(h, to);
        let y = panel_y(h);
        assert!((y - 28.).abs() < 0.1, "width {to}, panel y={y}");
    }
    h.key("escape");
    h.pass("plain_compare_keeps_visible_empty_panel_at_top_during_layout_switch");
    Ok(())
}
