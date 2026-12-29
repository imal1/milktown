use super::*;

fn writing_position(h: &mut Harness, byte: usize) -> (f32, f32) {
    h.apply(|ed, w, cx| {
        let pos = ed.doc.to_utf16(byte);
        let bounds = ed
            .bounds_for_range(pos..pos, Bounds::default(), w, cx)
            .unwrap();
        (bounds.origin.x.into(), bounds.origin.y.into())
    })
}

fn check_preview(h: &mut Harness, byte: usize, y: f32) {
    h.apply(|ed, _, _| {
        let (preview, _) = ed.plain_pages().unwrap();
        let rect = preview.screen(preview.page.caret(byte));
        assert!((rect.y - y).abs() < 0.1, "expected y={y}, got {}", rect.y);
        assert!(rect.intersects(preview.area));
    });
}

pub(super) fn run(h: &mut Harness) -> anyhow::Result<()> {
    let paragraph = format!("一段文字{}\n\n", "在不同宽度下会自动折行。".repeat(8));
    let body = paragraph.repeat(15);
    let text = format!("{body}{}定位点\n\n{body}", "正在核对的内容".repeat(10));
    let point = text.find("定位点").unwrap();
    open(h, Start::Text(text.clone()))?;
    let (x, y) = writing_position(h, point);
    scroll(h, 450., 250., y - 320.);
    h.click(x + 0.5, 330., false);
    assert_eq!(h.apply(|ed, _, _| ed.doc.cursor()), point);
    h.key("cmd-alt-/");
    check_preview(h, point, 320.);
    for width in [1240., 920., 1160., 650.] {
        resize(h, width);
        check_preview(h, point, 320.);
    }
    scroll(h, 240., 250., 800.);
    h.key("escape");
    assert_eq!(writing_position(h, point).1, 320.);
    h.text("这里");
    assert_eq!(h.source(), text.replace("定位点", "这里定位点"));
    h.pass("plain_compare_keeps_visible_caret_line_and_returns_to_edit_after_scroll");

    open(h, Start::Text(text.clone()))?;
    let top = body.len();
    let (_, y) = writing_position(h, top);
    scroll(h, 450., 250., y - 26.);
    assert!(writing_position(h, 0).1 < 0.);
    h.key("cmd-alt-/");
    check_preview(h, top, 26.);
    for width in [1320., 980., 1200., 750.] {
        resize(h, width);
        check_preview(h, top, 26.);
    }
    scroll(h, 730., 250., -500.);
    h.key("cmd-alt-/");
    assert_eq!(writing_position(h, top).1, 26.);
    h.text("继续");
    assert_eq!(h.source(), format!("继续{text}"));
    h.pass("plain_compare_keeps_top_content_when_caret_is_offscreen");

    open(h, Start::Text(text))?;
    h.key("cmd-alt-/");
    let y = h.apply(|ed, _, _| {
        let (preview, _) = ed.plain_pages().unwrap();
        preview.screen(preview.page.caret(top)).y
    });
    // Further scrolling up at the top must leave the next movement unchanged.
    scroll(h, 210., 250., -500.);
    scroll(h, 210., 250., y - 28.);
    check_preview(h, top, 28.);
    for width in [1210., 990., 1400.] {
        resize(h, width);
        check_preview(h, top, 28.);
    }
    h.key("escape");
    assert!(writing_position(h, 0).1 > 30.);
    h.pass("plain_compare_resizing_after_scroll_tracks_new_reading_position");

    let link = format!("[地址](https://example.org/{})", "long/".repeat(240));
    let middle = body.len() + link.len() / 2;
    open(h, Start::Text(format!("{body}{link}\n\n{body}")))?;
    h.key("cmd-alt-/");
    // Halfway through the URL, the matching preview is alignment space.
    for x in [730., 210.] {
        let (byte, y) = h.apply(|ed, _, _| {
            let (_, source) = ed.plain_pages().unwrap();
            let row = source.page.row_at(middle).unwrap();
            (row.range().start, source.screen(row.rect).y)
        });
        scroll(h, x, 250., y - 28.);
        for width in [960., 1370., 1020., 1210., 960.] {
            resize(h, width);
            h.apply(|ed, _, _| {
                let (_, source) = ed.plain_pages().unwrap();
                let rect = source.screen(source.page.caret(byte));
                assert!((rect.y - 28.).abs() < 0.1, "width {width}, y={}", rect.y);
                assert!(rect.intersects(source.area));
            });
        }
        scroll(h, x, 250., -100_000.);
    }
    h.key("escape");
    h.pass("plain_compare_keeps_wrapped_link_position_across_repeated_resizes");
    Ok(())
}
