use super::Harness;
use gpui::{
    Bounds, EntityInputHandler, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    PlatformInput, ScrollDelta, ScrollEvent, point, px,
};

fn mouse(h: &mut Harness, from: (f32, f32), to: (f32, f32), clicks: usize) {
    let start = point(px(from.0), px(from.1));
    let end = point(px(to.0), px(to.1));
    h.cx.update_window(h.win.into(), |_, w, cx| w.simulate_mouse_move(start, cx))
        .unwrap();
    h.draw();
    h.cx.update_window(h.win.into(), |_, w, cx| {
        w.dispatch_event(
            PlatformInput::MouseDown(MouseDownEvent {
                position: start,
                button: MouseButton::Left,
                click_count: clicks,
                ..Default::default()
            }),
            cx,
        );
        if from != to {
            w.dispatch_event(
                PlatformInput::MouseMove(MouseMoveEvent {
                    position: end,
                    pressed_button: Some(MouseButton::Left),
                    ..Default::default()
                }),
                cx,
            );
        }
        w.dispatch_event(
            PlatformInput::MouseUp(MouseUpEvent {
                position: end,
                button: MouseButton::Left,
                click_count: clicks,
                ..Default::default()
            }),
            cx,
        );
    })
    .unwrap();
    h.draw();
}

fn wheel(h: &mut Harness, x: f32, dy: f32, command: bool) {
    h.cx.update_window(h.win.into(), |_, w, cx| {
        w.dispatch_event(
            PlatformInput::Scroll(ScrollEvent {
                position: point(px(x), px(226.)),
                delta: ScrollDelta::Pixels(point(px(0.), px(dy))),
                modifiers: gpui::Modifiers {
                    platform: command,
                    ..Default::default()
                },
                ..Default::default()
            }),
            cx,
        );
    })
    .unwrap();
    h.draw();
}

pub(super) fn exercise(h: &mut Harness) {
    const TABLE: &str = "| Qty | Name |\n| ---: | --- |\n| 2 | milk |\n| 7 | tea |";
    h.key("cmd-a");
    h.text(TABLE);
    h.act(&format!("goto:{}", TABLE.find("milk").unwrap()));
    let (a, b, top, x, first, second) = h.apply(|ed, _, _| {
        let (r, widths) = ed.page.active_table.as_ref().unwrap();
        let row_center = |text: &str| {
            let caret = ed.page.caret(TABLE.find(text).unwrap());
            caret.y + caret.h / 2. + 30.
        };
        (
            r.x + widths[0] / 2.,
            r.x + widths[0] + widths[1] / 2.,
            r.y + 30.,
            r.x - 6.,
            row_center("milk"),
            row_center("tea"),
        )
    });
    mouse(h, (a, top), (b, top), 1);
    assert_eq!(
        h.source(),
        "| Name | Qty |\n| --- | ---: |\n| milk | 2 |\n| tea | 7 |"
    );
    h.key("cmd-z");
    assert_eq!(h.source(), TABLE);
    mouse(h, (x, first), (x, second), 1);
    assert_eq!(
        h.source(),
        "| Qty | Name |\n| ---: | --- |\n| 7 | tea |\n| 2 | milk |"
    );
    h.key("cmd-z");
    assert_eq!(h.source(), TABLE);
    h.pass("table_handle_drag_reorders_values_and_alignment_then_undo");

    const SHORT: &str = "| ID | City | Tag |\n| --- | --- | --- |\n| 1 |\n| 2 | 杭州 | 茶 |";
    h.key("cmd-a");
    h.text(SHORT);
    let city = SHORT.find("杭州").unwrap();
    h.act(&format!("goto:{city}"));
    h.key("up");
    h.key("cmd-right");
    assert_eq!(h.source(), SHORT);
    h.text("苏州");
    assert_eq!(h.source(), SHORT.replace("| 1 |", "| 1 | 苏州 |"));
    h.key("cmd-z");
    h.act(&format!("goto:{city}"));
    let (x, y) = h.apply(|ed, _, _| {
        let (r, widths) = ed.page.active_table.as_ref().unwrap();
        (
            r.x + widths[0] + 12.,
            ed.page.caret(SHORT.find("1 |").unwrap()).y + 36.,
        )
    });
    h.click_button(x, y, false, MouseButton::Right);
    h.key("escape");
    h.text("南京");
    assert_eq!(h.source(), SHORT.replace("| 1 |", "| 1 | 南京 |"));
    h.key("cmd-z");
    assert_eq!(h.source(), SHORT);
    h.pass("table_vertical_navigation_and_right_click_create_missing_cell_only_on_input");

    horizontal_table_navigation(h);
    table_separator_selection(h);

    let bounds = |h: &mut Harness| {
        h.apply(|ed, w, cx| ed.bounds_for_range(0..4, Bounds::default(), w, cx).unwrap())
    };
    h.key("cmd-a");
    h.text("First line\n\nBody");
    h.key("cmd-up");
    let normal = bounds(h);
    h.key("cmd-shift--");
    assert!(bounds(h).size.width < normal.size.width);
    h.key("cmd-shift-0");
    assert_eq!(bounds(h), normal);
    wheel(h, 450., 150., true);
    assert!(bounds(h).size.width > normal.size.width);
    h.key("cmd-shift-0");
    h.act("magnify");
    wheel(h, 450., 150., true);
    assert_eq!(bounds(h), normal);
    h.act("magnify");
    h.act("firstIndent");
    assert!(bounds(h).origin.x > normal.origin.x);
    h.act("firstIndent");
    assert_eq!(h.source(), "First line\n\nBody");
    h.pass("zoom_shortcuts_command_wheel_and_indent_only_change_layout");

    h.key("cmd-ctrl-1");
    let open = bounds(h);
    assert!(open.origin.x > normal.origin.x);
    mouse(h, (270., 216.), (350., 216.), 1);
    let wider = bounds(h);
    assert!(wider.origin.x > open.origin.x);
    h.key("cmd-shift-l");
    assert_eq!(bounds(h), normal);
    h.key("cmd-shift-l");
    assert_eq!(bounds(h), wider);
    mouse(h, (350., 216.), (350., 216.), 2);
    assert_eq!(bounds(h), open);
    h.key("cmd-shift-l");
    h.pass("drag_sidebar_divider_remembers_width_and_double_click_resets");

    h.key("cmd-a");
    h.text(&"Text on a line.\n\n".repeat(100));
    h.key("cmd-up");
    let start = bounds(h);
    wheel(h, 470., -320., false);
    assert!(bounds(h).origin.y < start.origin.y);
    h.key("cmd-shift-=");
    assert!(bounds(h).origin.y < start.origin.y);
    h.act("actual");
    h.act("selection");
    assert_eq!(bounds(h).origin.y, start.origin.y);
    mouse(h, (954., 42.), (954., 185.), 1);
    assert!(bounds(h).origin.y < start.origin.y - px(100.));
    h.key("cmd-up");
    h.key("shift-pagedown");
    assert!(h.selected().starts_with("Text on a line.") && h.selected().len() > 50);
    h.key("pageup");
    assert_eq!(h.selected(), "");
    h.pass("scrollbar_and_wheel_leave_caret_and_page_keys_extend_selection");
    h.key("cmd-up");
    let first = bounds(h);
    let position = point(first.origin.x + px(0.5), first.origin.y + px(4.));
    let bottom = point(position.x, px(699.));
    h.cx.update_window(h.win.into(), |_, w, cx| w.simulate_mouse_move(position, cx))
        .unwrap();
    h.draw();
    h.cx.update_window(h.win.into(), |_, w, cx| {
        w.dispatch_event(
            PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Left,
                position,
                click_count: 1,
                ..Default::default()
            }),
            cx,
        );
        w.dispatch_event(
            PlatformInput::MouseMove(MouseMoveEvent {
                position: bottom,
                pressed_button: Some(MouseButton::Left),
                ..Default::default()
            }),
            cx,
        );
    })
    .unwrap();
    h.draw();
    let before = h.selected();
    // Keep the pointer in the bottom edge while the view advances through
    // several frames, far enough to expose the next line.
    for _ in 0..16 {
        h.apply(|ed, w, cx| ed.tick(w, cx));
        h.draw();
    }
    h.cx.update_window(h.win.into(), |_, w, cx| {
        w.dispatch_event(
            PlatformInput::MouseUp(MouseUpEvent {
                button: MouseButton::Left,
                position: bottom,
                click_count: 1,
                ..Default::default()
            }),
            cx,
        );
    })
    .unwrap();
    h.draw();
    let after = bounds(h).origin.y;
    assert!(
        after < first.origin.y,
        "drag {:?} to {after:?}, selection {}..{}",
        first.origin.y,
        before.len(),
        h.selected().len()
    );
    assert!(h.selected().starts_with(&before));
    assert!(
        h.selected().len() > before.len(),
        "scroll {:?} to {after:?}, selection {}..{}",
        first.origin.y,
        before.len(),
        h.selected().len()
    );
    assert_eq!(h.source(), "Text on a line.\n\n".repeat(100));
    h.pass("drag_past_viewport_scrolls_and_extends_selection_without_moving_text");
}

fn horizontal_table_navigation(h: &mut Harness) {
    const SHORT: &str = "| A | B | C |\n|---|---|---|\n| 1 |\n| 2 |\n| 3 |";
    h.key("cmd-a");
    h.text(SHORT);
    let first = SHORT.find("1 |").unwrap() + 1;
    for (keys, target, replacement) in [
        (&["right", "left"][..], "| 1 |", "| 1茶 |"),
        (&["right", "right", "left"][..], "| 1 |", "| 1 | 茶 |"),
        (&["right", "right", "right"][..], "| 2 |", "| 茶2 |"),
    ] {
        h.act(&format!("goto:{first}"));
        for key in keys {
            h.key(key);
        }
        assert_eq!(h.source(), SHORT);
        h.text("茶");
        assert_eq!(h.source(), SHORT.replace(target, replacement), "{keys:?}");
        h.key("cmd-z");
        assert_eq!(h.source(), SHORT);
    }

    h.act(&format!("goto:{}", SHORT.find("3 |").unwrap() + 1));
    h.key("right");
    h.key("right");
    h.key("right");
    assert_eq!(h.source(), SHORT);
    h.text("末");
    assert_eq!(h.source(), SHORT.replace("| 3 |", "| 3 |   | 末 |"));
    h.key("cmd-z");
    assert_eq!(h.source(), SHORT);
    h.pass("horizontal_arrows_visit_missing_cells_and_stop_at_the_last_column");
}

fn table_separator_selection(h: &mut Harness) {
    const TABLE: &str = "| A | B |\n|---|---|\n| 1 | 2 |";
    h.key("cmd-a");
    h.text(TABLE);
    h.key("cmd-/");
    h.act("goto:4");
    h.key("shift-right");
    h.key("cmd-/");
    assert_eq!(h.selected(), "|");
    h.key("backspace");
    assert_eq!(h.source(), TABLE);

    // A platform text range uses the original UTF-16 text, including the alignment row.
    let rule = TABLE.find("---").unwrap();
    h.apply(|ed, w, cx| ed.set_selected_text_range(rule..rule, w, cx));
    h.draw();
    h.key("right");
    h.text("茶");
    assert_eq!(h.source(), TABLE.replace("| 1 |", "| 茶1 |"));
    h.key("cmd-z");
    assert_eq!(h.source(), TABLE);
    h.pass("rich_table_keeps_source_selected_separator_and_moves_off_alignment_row");
}
