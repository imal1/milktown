use super::*;

pub(super) fn double_click(h: &mut Harness, x: f32, y: f32) {
    h.click(x, y, false);
    assert!(h.apply(|ed, _, _| ed.plain_pages().is_some()));
    let position = point(px(x), px(y));
    h.cx.update_window(h.win.into(), |_, w, cx| {
        w.dispatch_event(
            PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Left,
                position,
                click_count: 2,
                ..Default::default()
            }),
            cx,
        );
        w.dispatch_event(
            PlatformInput::MouseUp(MouseUpEvent {
                button: MouseButton::Left,
                position,
                click_count: 2,
                ..Default::default()
            }),
            cx,
        );
    })
    .unwrap();
    h.draw();
}

pub(super) fn run(h: &mut Harness, home: &Path) -> anyhow::Result<()> {
    let path = home.join("双击正文.md");
    let text = "开篇\r\n\r\n这句有错字。";
    fs::write(&path, text)?;
    open(h, Start::Path(path.clone()))?;
    for source in [false, true] {
        h.key("cmd-up");
        h.key("shift-right");
        assert_eq!(h.selected(), "开");
        h.key("cmd-alt-/");
        let (x, y) = h.apply(|ed, _, _| {
            let (left, right) = ed.plain_pages().unwrap();
            let pane = if source { right } else { left };
            let r = pane.screen(pane.page.caret(text.find('错').unwrap()));
            (r.x + 1., r.y + r.h * 0.5)
        });
        double_click(h, x, y);
        h.apply(|ed, _, _| {
            assert!(ed.plain_pages().is_none() && !ed.is_checked("source"));
            assert!(!ed.doc.dirty() && ed.disabled("undo"));
        });
        assert_eq!(h.source(), text);
        h.text("个");
        assert_eq!(h.source(), "开篇\r\n\r\n这句有个错字。");
        h.key("cmd-z");
        assert_eq!(h.source(), text);
    }
    assert_eq!(fs::read(path)?, text.as_bytes());
    h.pass("plain_compare_double_click_either_pane_returns_to_the_character_without_editing");

    let lead = "开头段落\n\n".repeat(30);
    let url = "long/".repeat(300);
    let body = "这是一段会自动折行的正文。".repeat(12);
    let prefix = format!("{lead}[短链接](https://example.org/{url})\n\n");
    let text = format!("{prefix}{body}远处锚点{body}\n\n{lead}");
    let target = text.find('锚').unwrap();
    for (source, width, from_source) in [
        (false, 960., false),
        (true, 960., true),
        (false, 680., true),
        (true, 680., false),
    ] {
        open(h, Start::Text(text.clone()))?;
        if from_source {
            h.key("cmd-/");
        }
        h.key("cmd-alt-/");
        resize(h, width);
        let position = |h: &mut Harness| {
            h.apply(|ed, _, _| {
                let (left, right) = ed.plain_pages().unwrap();
                let pane = if source { right } else { left };
                let row = pane.page.row_at(target).unwrap();
                assert!(row.range().start > prefix.len() && row.projection.text.contains('锚'));
                pane.screen(pane.page.caret(target))
            })
        };
        let before = position(h);
        assert!(before.y > 1400.);
        scroll(h, before.x, 250., before.y - 300.);
        let r = position(h);
        assert!((r.y - 300.).abs() < 0.1);
        double_click(h, r.x + 1., r.y + r.h * 0.5);
        h.apply(|ed, w, cx| {
            assert!(ed.plain_pages().is_none() && !ed.is_checked("source"));
            let pos = ed.doc.to_utf16(target);
            let caret = ed
                .bounds_for_range(pos..pos, Bounds::default(), w, cx)
                .unwrap();
            assert!(
                caret.origin.y > px(0.) && caret.bottom() < px(700.),
                "from source {from_source}, width {width}, {caret:?}"
            );
        });
        h.text("新");
        assert_eq!(h.source(), text.replace("锚点", "新锚点"));
        h.key("cmd-z");
        assert_eq!(h.source(), text);
    }
    h.pass("plain_compare_double_click_reveals_wrapped_text_after_tall_blocks_in_both_layouts");

    let text = "看 **重点** e\u{301} 和 👩🏽‍💻🇨🇳。";
    open(h, Start::Blank)?;
    h.text(text);
    for source in [false, true] {
        for glyph in ["e\u{301}", "👩🏽‍💻", "🇨🇳"] {
            let start = text.find(glyph).unwrap();
            let end = start + glyph.len();
            for (fraction, expected) in [(0.2, start), (0.8, end)] {
                h.key("cmd-alt-/");
                let (x, y) = h.apply(|ed, _, _| {
                    let (left, right) = ed.plain_pages().unwrap();
                    let pane = if source { right } else { left };
                    let a = pane.screen(pane.page.caret(start));
                    let b = pane.screen(pane.page.caret(end));
                    assert!(b.x > a.x);
                    (a.x + (b.x - a.x) * fraction, a.y + a.h * 0.5)
                });
                double_click(h, x, y);
                assert!(h.apply(|ed, _, _| ed.doc.dirty() && ed.plain_pages().is_none()));
                h.text("好");
                assert_eq!(
                    h.source(),
                    format!("{}好{}", &text[..expected], &text[expected..])
                );
                h.key("cmd-z");
                assert_eq!(h.source(), text);
            }
        }
    }
    h.key("cmd-z");
    assert_eq!(h.source(), "");
    h.pass("plain_compare_double_click_respects_grapheme_boundaries_and_prior_draft_undo");

    let path = home.join("重载后双击.md");
    fs::write(&path, "旧封面\n\n天气预报")?;
    open(h, Start::Path(path.clone()))?;
    h.key("cmd-down");
    h.key("shift-left");
    h.key("shift-left");
    assert_eq!(h.selected(), "预报");
    h.key("cmd-alt-/");
    let latest = "新封面\n\n天气晴";
    stale::replace_on_disk(h, &path, latest)?;
    let r = h.apply(|ed, _, _| {
        let (preview, source) = ed.plain_pages().unwrap();
        for pane in [preview, source] {
            assert_eq!(pane.page.rows[0].projection.text, "旧封面");
        }
        source.screen(source.page.caret("旧".len()))
    });
    double_click(h, r.x + 1., r.y + r.h * 0.5);
    assert_eq!(h.selected(), "晴");
    stale::check_return(h);
    h.apply(|ed, _, _| {
        assert_eq!(ed.page.rows[0].projection.text, "新封面");
        assert!(ed.doc.sel.head < ed.doc.sel.anchor && !ed.doc.dirty());
    });
    h.text("雨");
    assert_eq!(h.source(), "新封面\n\n天气雨");
    h.key("cmd-z");
    assert_eq!(h.source(), latest);
    assert_eq!(fs::read_to_string(path)?, latest);
    h.pass("plain_compare_double_click_after_reload_warns_and_keeps_latest_reverse_selection");

    open(h, Start::Blank)?;
    let original = "今日天气";
    h.text(original);
    h.key("shift-left");
    h.key("shift-left");
    assert_eq!(h.selected(), "天气");
    mac::call(
        "copy",
        json!({"text":"实况", "html":"<strong>实况</strong>", "markdown":null}),
    );
    h.key("cmd-v");
    assert_eq!(h.source(), original);
    h.key("cmd-alt-/");
    let deadline = Instant::now() + Duration::from_secs(8);
    while h.source() == original && Instant::now() < deadline {
        mac::call("pump", json!({"seconds":0.02}));
        h.apply(|ed, w, cx| ed.tick(w, cx));
        h.draw();
    }
    let latest = "今日**实况**";
    assert_eq!(h.source(), latest);
    let r = h.apply(|ed, _, _| {
        let (preview, _) = ed.plain_pages().unwrap();
        assert_eq!(preview.page.rows[0].projection.text, original);
        preview.screen(preview.page.caret("今".len()))
    });
    double_click(h, r.x + 1., r.y + r.h * 0.5);
    stale::check_return(h);
    h.text("！");
    assert_eq!(h.source(), "今日**实况**！");
    h.key("cmd-z");
    assert_eq!(h.source(), latest);
    h.key("cmd-z");
    assert_eq!(h.source(), original);
    assert_eq!(h.selected(), "天气");
    h.pass("plain_compare_double_click_after_async_paste_keeps_latest_caret_and_history");
    Ok(())
}
