use super::*;

fn send(h: &mut Harness, event: PlatformInput) {
    h.cx.update_window(h.win.into(), |_, w, cx| w.dispatch_event(event, cx))
        .unwrap();
    h.draw();
}

pub(super) fn wheel(h: &mut Harness, x: f32, y: f32, dy: f32) {
    send(
        h,
        PlatformInput::Scroll(gpui::ScrollEvent {
            position: point(px(x), px(y)),
            delta: gpui::ScrollDelta::Pixels(point(px(0.), px(dy))),
            ..Default::default()
        }),
    );
}

pub(super) fn hover(h: &mut Harness, (x, y): (f32, f32)) {
    h.cx.update_window(h.win.into(), |_, w, cx| {
        w.simulate_mouse_move(point(px(x), px(y)), cx)
    })
    .unwrap();
    h.draw();
}

// Paint each drag frame before sending the next event, including release.
fn drag(h: &mut Harness, from: (f32, f32), to: (f32, f32), cancel: bool) {
    hover(h, from);
    send(
        h,
        PlatformInput::MouseDown(MouseDownEvent {
            position: point(px(from.0), px(from.1)),
            button: MouseButton::Left,
            click_count: 1,
            ..Default::default()
        }),
    );
    for (x, y) in [((from.0 + to.0) / 2., (from.1 + to.1) / 2.), to] {
        send(
            h,
            PlatformInput::MouseMove(MouseMoveEvent {
                position: point(px(x), px(y)),
                pressed_button: Some(MouseButton::Left),
                ..Default::default()
            }),
        );
    }
    if cancel {
        h.key("escape");
    }
    send(
        h,
        PlatformInput::MouseUp(MouseUpEvent {
            position: point(px(to.0), px(to.1)),
            button: MouseButton::Left,
            click_count: 1,
            ..Default::default()
        }),
    );
}

pub(super) fn exercise(h: &mut Harness) {
    h.text("alpha beta gamma");
    h.key("cmd-up");
    h.key("cmd-d");
    assert_eq!(h.selected(), "alpha");
    let (from, to) = h.apply(|ed, _, _| {
        let at = |offset| {
            let r = ed.page.caret(offset);
            (r.x + 0.5, r.y + 40.)
        };
        (at(1), at(16))
    });
    for shift in [true, false] {
        send(
            h,
            PlatformInput::ModifiersChanged(gpui::ModifiersChangedEvent {
                modifiers: gpui::Modifiers {
                    shift,
                    ..Default::default()
                },
                ..Default::default()
            }),
        );
        assert_eq!(h.selected(), "alpha");
    }
    drag(h, from, to, true);
    assert_eq!(h.source(), "alpha beta gamma");
    assert_eq!(h.selected(), "alpha");
    drag(h, from, to, false);
    assert_eq!(h.source(), " beta gammaalpha");
    assert_eq!(h.selected(), "alpha");
    h.key("cmd-z");
    assert_eq!(h.source(), "alpha beta gamma");
    h.pass("escape_cancels_held_word_drag_and_next_release_moves_only_the_selection");

    let width = |h: &mut Harness| h.apply(|ed, _, _| ed.page.caret(16).x - ed.page.caret(0).x);
    let initial = width(h);
    let pinch = |h: &mut Harness| {
        send(
            h,
            PlatformInput::Pinch(PinchEvent {
                position: point(px(300.), px(100.)),
                delta: 0.3,
                ..Default::default()
            }),
        );
    };
    h.act("set:magnify:false");
    pinch(h);
    assert_eq!(width(h), initial);
    h.act("magnify");
    pinch(h);
    assert!(width(h) > initial);
    h.key("cmd-shift-0");
    assert_eq!(width(h), initial);
    h.act("fullscreen");
    assert!(h.apply(|_, w, _| w.is_fullscreen()));
    h.act("fullscreen");
    assert!(!h.apply(|_, w, _| w.is_fullscreen()));
    assert_eq!(h.source(), "alpha beta gamma");
    assert_eq!(h.selected(), "alpha");
    h.pass("pinch_obeys_magnification_and_fullscreen_preserves_document_and_selection");
    table_drag(h);
}

fn table_drag(h: &mut Harness) {
    const GRID: &str = "| Drink | Qty |\n| --- | ---: |\n| tea | 2 |\n| milk | 3 |";
    h.key("cmd-a");
    h.text(GRID);
    h.act(&format!("goto:{}", GRID.find("tea").unwrap()));
    let (from, last, milk, tea) = h.apply(|ed, _, _| {
        let (rect, widths) = ed.page.active_table.as_ref().unwrap();
        let row = |word: &str| {
            let r = ed.page.caret(GRID.find(word).unwrap());
            (rect.x - 6., r.y + 30. + r.h / 2.)
        };
        (
            (rect.x + widths[0] / 2., rect.y + 30.),
            (rect.right() + 2., rect.y + 30.),
            row("milk"),
            row("tea"),
        )
    });
    drag(h, from, (last.0, 440.), false);
    assert_eq!(h.source(), GRID);
    drag(h, from, last, false);
    assert_eq!(
        h.source(),
        "| Qty | Drink |\n| ---: | --- |\n| 2 | tea |\n| 3 | milk |"
    );
    h.key("cmd-z");
    assert_eq!(h.source(), GRID);
    drag(h, milk, tea, false);
    assert_eq!(
        h.source(),
        "| Drink | Qty |\n| --- | ---: |\n| milk | 3 |\n| tea | 2 |"
    );
    h.key("cmd-z");
    assert_eq!(h.source(), GRID);
    h.pass(
        "table_drag_outside_cancels_and_drop_just_past_last_column_moves_alignment_with_content",
    );
}
