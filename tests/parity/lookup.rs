use super::{Harness, mac};
use gpui::{MouseButton, MousePressureEvent, PlatformInput, PressureStage, point, px};
use serde_json::json;

pub(super) fn exercise(h: &mut Harness) {
    let context = |h: &mut Harness, offset| {
        let c = h.apply(|ed, _, _| ed.page.caret(offset));
        h.click_button(c.x + 0.5, c.y + 40., false, MouseButton::Right);
    };
    h.key("cmd-a");
    h.text("writting notes");
    h.act("set:spell:true");
    h.act("set:inspectMenu:true");
    context(h, 3);
    h.scroll_settings(36.);
    h.key("escape");
    h.act("goto:3");
    h.act("correct:writing");
    assert_eq!(h.source(), "writing notes");
    h.key("cmd-z");
    assert_eq!(h.source(), "writting notes");
    h.act("set:spell:false");
    h.act("set:inspectMenu:false");
    h.act("set:textReplacement:false");
    h.act("set:autocorrect:true");
    h.key("cmd-a");
    h.text("1234");
    h.text("!");
    assert_eq!(h.source(), "1234!");
    h.act("set:autocorrect:false");
    h.pass("spelling_correction_replaces_only_target_word_and_preserves_numeric_input");

    // A headless window cannot present a Contacts picker. Check that the
    // cancelled request leaves selection and undo history intact.
    assert_eq!(
        h.apply(|_, w, _| mac::invoke(Some(w), "window", json!({}))),
        0
    );
    h.key("cmd-a");
    h.text("hello world");
    h.key("cmd-up");
    h.key("cmd-d");
    context(h, 3);
    h.key("up");
    h.key("right");
    h.key("left");
    h.key("up");
    h.key("right");
    h.key("down");
    h.key("enter");
    h.apply(|ed, w, cx| ed.tick(w, cx));
    assert_eq!(h.selected(), "hello");
    assert_eq!(h.source(), "hello world");
    h.text("你好");
    assert_eq!(h.source(), "你好 world");
    h.key("cmd-z");
    assert_eq!(h.source(), "hello world");
    h.act("readonly");
    h.act("pick-contact:name");
    h.act("readonly");
    assert_eq!(h.source(), "hello world");
    h.pass("unavailable_services_and_cancelled_contact_picker_keep_the_selection");

    h.key("cmd-a");
    h.text("    ");
    h.key("cmd-a");
    h.key("cmd-ctrl-d");
    assert_eq!(h.selected(), "    ");
    h.text("alpha beta");
    h.key("cmd-up");
    h.key("cmd-d");
    h.key("cmd-f");
    let second = h.apply(|ed, _, _| ed.page.caret(8));
    h.cx.update_window(h.win.into(), |_, w, cx| {
        for stage in [PressureStage::Force, PressureStage::Zero] {
            w.dispatch_event(
                PlatformInput::MousePressure(MousePressureEvent {
                    position: point(px(second.x + 0.5), px(second.y + 40.)),
                    stage,
                    pressure: 0.96,
                    ..Default::default()
                }),
                cx,
            );
        }
    })
    .unwrap();
    h.draw();
    h.key("escape");
    assert_eq!(h.selected(), "alpha");
    h.key("cmd-a");
    h.text(&"汉".repeat(2800));
    h.key("cmd-a");
    h.key("cmd-ctrl-d");
    assert_eq!(h.selected(), h.source());
    h.pass("lookup_ignores_blank_excessive_and_find_field_pressure_selections");

    const ANCHOR: &str = "[jump](#chapter)\n\n# Chapter\n\n正文";
    h.key("cmd-a");
    h.text(ANCHOR);
    h.act("set:ctrlLink:false");
    h.key("cmd-up");
    let link = h.apply(|ed, _, _| ed.page.caret(2));
    h.click(link.x + 0.5, link.y + 40., false);
    h.key("cmd-l");
    assert!(
        h.selected().contains("Chapter"),
        "selected {:?}",
        h.selected()
    );
    h.act("set:ctrlLink:true");
    h.key("cmd-up");
    h.key("cmd-a");
    let caret = h.apply(|ed, _, _| ed.page.caret(2));
    h.click(caret.x + 0.5, caret.y + 40., false);
    assert_eq!(h.selected(), "");
    assert_eq!(h.source(), ANCHOR);
    h.pass("internal_link_click_jumps_to_heading_and_clicking_selection_drops_highlight");
}
