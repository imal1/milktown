use super::*;
use std::ops::Range;

fn move_to(h: &mut Harness, x: f32, y: f32) {
    h.cx.update_window(h.win.into(), |_, w, cx| {
        w.simulate_mouse_move(point(px(x), px(y)), cx)
    })
    .unwrap();
    h.draw();
}

fn row_point(h: &mut Harness, markdown: bool, line: usize) -> (f32, f32) {
    h.apply(|ed, _, _| {
        let (preview, source) = ed.plain_pages().unwrap();
        let pane = if markdown { source } else { preview };
        let row = pane.page.rows.iter().find(|r| r.logical == line).unwrap();
        let r = pane.screen(row.rect);
        let p = (r.x + 8., r.y + r.h / 2.);
        assert!(pane.area.contains(p.0, p.1));
        p
    })
}

fn check_pair(h: &mut Harness, lines: Range<usize>) -> anyhow::Result<()> {
    let shot = h.cx.capture_screenshot(h.win.into())?;
    h.apply(|ed, w, _| {
        let (preview, source) = ed.plain_pages().unwrap();
        let scale = w.scale_factor();
        let mut tint = None;
        for pane in [preview, source] {
            for row in &pane.page.rows {
                let r = pane.screen(row.rect);
                // Sample the empty trailing part of each visible row.
                let x = pane.area.right() - 45.;
                let y = r.y + r.h / 2.;
                if !(pane.area.y..pane.area.bottom()).contains(&y) {
                    continue;
                }
                let [r, g, b, _] = shot.get_pixel((x * scale) as u32, (y * scale) as u32).0;
                let color = u32::from_be_bytes([0, r, g, b]);
                assert_eq!(
                    color != ed.theme.bg,
                    lines.contains(&row.logical),
                    "line {} at ({x}, {y}), color {color:06x}, expected {lines:?}",
                    row.logical
                );
                if lines.contains(&row.logical) {
                    assert_eq!(*tint.get_or_insert(color), color);
                }
            }
        }
        assert_eq!(tint.is_some(), !lines.is_empty());
        if let Some(color) = tint {
            let contrast = |c: u32| {
                c.to_be_bytes()
                    .into_iter()
                    .zip(ed.theme.bg.to_be_bytes())
                    .map(|(a, b)| a.abs_diff(b))
                    .max()
                    .unwrap()
            };
            assert!(contrast(color) < contrast(ed.theme.select));
        }
    });
    Ok(())
}

pub(super) fn run(h: &mut Harness) -> anyhow::Result<()> {
    let text = "# 外出清单\n- 证件\n  - 护照\n    - 复印件\n  - 车票\n- 衣物\n- 药品\n> 记得提前出发\n> > 带上雨伞\n> 明早出门\n\n到站后联系。";
    open(h, Start::Text(text.into()))?;
    h.key("cmd-alt-/");
    for (markdown, line, expected) in [(false, 3, 1..7), (true, 8, 7..10), (false, 11, 11..12)] {
        let (x, y) = row_point(h, markdown, line);
        move_to(h, x, y);
        check_pair(h, expected)?;
    }
    // The list is taller in the preview. Alignment space on the right is empty.
    let gap = h.apply(|ed, _, _| {
        let (_, source) = ed.plain_pages().unwrap();
        let row = |line: usize| source.screen(source.page.rows[line].rect);
        assert!(row(6).bottom() < row(7).y);
        (row(6).bottom() + row(7).y) / 2.
    });
    move_to(h, 200., gap);
    check_pair(h, 1..7)?;
    move_to(h, 180., 18.);
    check_pair(h, 0..0)?;
    let (x, y) = row_point(h, true, 3);
    // macOS can deliver only an exit at the edge, without a final move.
    // Leaving from a gap must also stop later momentum events from lighting a block.
    for (click_x, click_y, expected) in [(x, y, 1..7), (700., gap, 0..0)] {
        h.click(click_x, click_y, false);
        check_pair(h, expected)?;
        h.cx.update_window(h.win.into(), |_, w, cx| {
            w.dispatch_event(
                PlatformInput::MouseExited(gpui::MouseExitEvent {
                    position: point(px(960.), px(click_y)),
                    ..Default::default()
                }),
                cx,
            )
        })
        .unwrap();
        h.draw();
        check_pair(h, 0..0)?;
        scroll(h, x, y, 8.);
        check_pair(h, 0..0)?;
    }
    h.key("escape");
    assert_eq!(h.source(), text);
    h.pass("plain_compare_hover_pairs_whole_lists_quotes_and_only_the_current_paragraph");

    let text = format!(
        "出发之前\n- 证件\n{}- 衣物\n\n到站后联系。",
        "  - 待办事项\n".repeat(60)
    );
    open(h, Start::Text(text))?;
    h.key("cmd-alt-/");
    let (x, y) = row_point(h, true, 8);
    move_to(h, x, y);
    check_pair(h, 1..63)?;
    scroll(h, x, y, 900.);
    check_pair(h, 1..63)?;
    let shot = h.cx.capture_screenshot(h.win.into())?;
    let (scale, bg) = h.apply(|ed, w, _| (w.scale_factor(), ed.theme.bg));
    for x in [120., 600.] {
        let [r, g, b, _] = shot.get_pixel((x * scale) as u32, (20. * scale) as u32).0;
        assert_eq!(u32::from_be_bytes([0, r, g, b]), bg);
    }
    h.key("escape");
    h.pass("plain_compare_long_list_hover_scrolls_under_the_title_bar");

    let text = "出发之前\n> 行程提醒\n> > 提前办理登机手续\n> 请保存电子凭证\n\n抵达后乘车。\n\n"
        .repeat(7);
    open(h, Start::Text(text))?;
    h.act("theme:Night");
    resize(h, 480.);
    h.key("cmd-alt-/");
    let resting = h.cx.capture_screenshot(h.win.into())?;
    for markdown in [false, true] {
        let (x, y) = row_point(h, markdown, 2);
        move_to(h, x, y);
        check_pair(h, 1..4)?;
    }
    // The two rules before the nested quote should retain their own color
    // and at least half of their normal contrast against the tinted background.
    let hovered = h.cx.capture_screenshot(h.win.into())?;
    let (x, y) = row_point(h, false, 2);
    let scale = h.apply(|_, w, _| w.scale_factor());
    let y = (y * scale) as u32;
    let rules: Vec<_> = (0..((x - 8.) * scale) as u32)
        .filter(|&i| resting.get_pixel(i, y) != resting.get_pixel(0, y))
        .collect();
    assert_eq!(rules.chunk_by(|a, b| *a + 1 == *b).count(), 2);
    for x in rules {
        let rule = resting.get_pixel(x, y);
        assert_eq!(hovered.get_pixel(x, y), rule);
        let contrast = |shot: &image::RgbaImage| {
            rule.0
                .into_iter()
                .zip(shot.get_pixel(0, y).0)
                .map(|(a, b)| u16::from(a.abs_diff(b)))
                .sum::<u16>()
        };
        assert!(
            contrast(&hovered) * 2 >= contrast(&resting),
            "rule {rule:?}, tinted background {:?}",
            hovered.get_pixel(0, y)
        );
    }
    let (x, y) = row_point(h, true, 0);
    move_to(h, x, y);
    check_pair(h, 0..1)?;
    // The pointer stays still. The preview quote moves underneath it.
    resize(h, 960.);
    check_pair(h, 1..4)?;
    resize(h, 480.);
    check_pair(h, 0..1)?;
    let (x, y) = row_point(h, true, 2);
    let (_, target) = row_point(h, true, 5);
    scroll(h, x, y, target - y);
    check_pair(h, 5..6)?;
    h.key("escape");
    h.act("theme:GitHub");
    h.pass("plain_compare_hover_follows_night_stacked_pairs_after_resize_and_scroll");

    let selected = "出发\n\n- 车票\t";
    let text = format!("{selected}复印件");
    open(h, Start::Blank)?;
    h.text(&text);
    h.key("shift-left");
    h.key("cmd-alt-/");
    let from = selection::source_point(h, 0);
    let to = selection::source_point(h, selected.len());
    let left = selection::source_point(h, selected.len() - 1);
    move_to(h, from.x.into(), from.y.into());
    check_pair(h, 0..1)?;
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
            PlatformInput::MouseMove(gpui::MouseMoveEvent {
                position: to,
                pressed_button: Some(MouseButton::Left),
                ..Default::default()
            }),
            cx,
        );
    })
    .unwrap();
    h.draw();
    let selected_tab = |h: &mut Harness| -> anyhow::Result<()> {
        let shot = h.cx.capture_screenshot(h.win.into())?;
        h.apply(|ed, w, _| {
            let scale = w.scale_factor();
            let x = f32::from(left.x + to.x) * 0.5;
            let [r, g, b, _] = shot
                .get_pixel((x * scale) as u32, (f32::from(to.y) * scale) as u32)
                .0;
            assert_eq!(u32::from_be_bytes([0, r, g, b]), ed.theme.select);
        });
        Ok(())
    };
    selected_tab(h)?;
    check_pair(h, 0..0)?;
    h.cx.update_window(h.win.into(), |_, w, cx| {
        w.dispatch_event(
            PlatformInput::MouseUp(MouseUpEvent {
                button: MouseButton::Left,
                position: to,
                click_count: 1,
                ..Default::default()
            }),
            cx,
        )
    })
    .unwrap();
    h.draw();
    check_pair(h, 2..3)?;
    selected_tab(h)?;
    h.key("cmd-c");
    assert_eq!(mac::call("paste", json!({}))["text"], selected);
    h.key("escape");
    assert_eq!(h.selected(), "件");
    assert_eq!(h.source(), text);
    h.key("cmd-z");
    assert_eq!(h.source(), "");
    h.pass(
        "plain_compare_drag_hides_hover_until_release_without_masking_selection_or_changing_undo",
    );

    Ok(())
}
