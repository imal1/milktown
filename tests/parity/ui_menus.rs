use super::{pointer::hover, *};

pub(super) fn exercise(h: &mut Harness) -> anyhow::Result<()> {
    h.click_button(101., 83., false, MouseButton::Right);
    h.click(156., 205., false);
    hover(h, (162., 205.));
    h.key("down");
    h.key("down");
    h.key("enter");
    assert_eq!(h.source(), "## ");
    h.key("cmd-z");
    assert_eq!(h.source(), "");
    h.pass("hovering_the_parent_row_keeps_the_heading_submenu_available_to_the_keyboard");
    h.click_button(101., 83., false, MouseButton::Right);
    h.click(156., 205., false);
    h.key("left");
    h.key("enter");
    h.key("down");
    h.key("enter");
    assert_eq!(h.source(), "# ");
    h.key("cmd-z");
    h.click_button(101., 83., false, MouseButton::Right);
    h.click(812., 350., false);
    h.text("draft");
    assert_eq!(h.source(), "draft");
    h.key("cmd-z");
    assert_eq!(h.source(), "");
    h.pass("enter_reopens_the_parent_submenu_and_an_outside_click_dismisses_a_new_menu");
    contextual(h);
    counts(h);
    compact_picker(h)?;
    Ok(())
}

fn contextual(h: &mut Harness) {
    let body = "[TOC]\n\n# First\n\n## Second\n\nEnd";
    h.text(body);
    let target = h.apply(|ed, _, _| {
        ed.page
            .art
            .iter()
            .rfind(|art| {
                art.action
                    .as_ref()
                    .is_some_and(|id| id.starts_with("goto:"))
            })
            .unwrap()
            .rect
    });
    h.click_button(
        target.x + 4.,
        target.y + 30. + target.h / 2.,
        false,
        MouseButton::Right,
    );
    h.key("escape");
    h.key("cmd-l");
    assert_eq!(h.selected(), "## Second");
    h.text("## Revised");
    assert_eq!(h.source(), body.replace("Second", "Revised"));
    h.key("cmd-z");
    assert_eq!(h.source(), body);
    h.pass("right_click_table_of_contents_then_dismiss_selects_the_target_heading_for_editing");

    h.act("readonly");
    h.key("cmd-/");
    h.click_button(134., 84., false, MouseButton::Right);
    h.key("escape");
    h.key("cmd-/");
    assert_eq!(h.source(), body);
    h.act("readonly");
    h.key("cmd-a");
    h.text("term and text");
    h.key("cmd-up");
    h.key("cmd-d");
    assert_eq!(h.selected(), "term");
    assert_eq!(
        std::env::var("MILKTOWN_TEST_CLIPBOARD").as_deref(),
        Ok("isolated")
    );
    // Native open and shortcut setup return unavailable in this process.
    // A blocked external action must leave the selected text editable.
    for action in ["web-search", "shortcuts-setup", "themes-gallery"] {
        h.act(action);
        assert_eq!(h.selected(), "term");
        assert_eq!(h.source(), "term and text");
    }
    h.text("new");
    assert_eq!(h.source(), "new and text");
    h.pass("blocked_external_menu_actions_do_not_collapse_the_selection_or_consume_later_input");
}

fn counts(h: &mut Harness) {
    h.act("set:locale:简体中文");
    h.key("cmd-a");
    h.text("一行\n二行\n三行");
    h.key("cmd-l");
    h.click(909., 687., false);
    hover(h, (903., 592.));
    h.key("escape");
    assert_eq!(h.selected(), "三行");
    h.click(185., 686., false);
    h.apply(|ed, _, _| assert_eq!(ed.active_dialog().map(|d| d.1), Some("跳转到行")));
    h.key("cmd-a");
    h.text("2");
    h.key("enter");
    h.text("新");
    assert_eq!(h.source(), "一行\n新二行\n三行");
    h.act("set:locale:English");
    h.pass("escape_from_word_count_keeps_selection_and_chinese_line_jump_places_the_next_edit");

    h.key("cmd-a");
    let long = ("a".repeat(100) + "\n\n").repeat(1000);
    h.text(&long);
    h.key("cmd-up");
    h.key("cmd-f");
    h.text("a");
    h.key("shift-enter");
    assert!(h.selected() == "a");
    h.key("escape");
    h.text("Z");
    let changed = h.source();
    assert_eq!(changed.len(), long.len());
    assert!(changed.ends_with("aaaZ\n\n"));
    assert!(long.starts_with(&changed[..changed.len() - 3]));
    h.key("cmd-a");
    h.key("backspace");
    assert_eq!(h.source(), "");
    h.pass("find_previous_wraps_to_the_last_match_with_a_six_digit_count");
}

fn compact_picker(h: &mut Harness) -> anyhow::Result<()> {
    let original = h.win;
    h.win = h.cx.open_window(size(px(960.), px(310.)), |w, app| {
        app.new(|cx| Editor::new(Start::Blank, w, cx))
    })?;
    h.draw();
    h.act("theme:Night");
    h.text("line 1\nline 2\nline 3\nline 4\nline 5\nline 6\n");
    let before = h.source();
    let caret = h.apply(|ed, _, _| ed.page.caret(before.len()));
    h.act("table");
    let x = caret.x + 28.;
    hover(h, (x, 66.));
    h.click(x, 66., false);
    let table = h.apply(|ed, _, _| milktown::table::Table::current(&ed.doc).unwrap());
    assert_eq!((table.rows.len(), table.delim.len()), (3, 2));
    h.text("Cell");
    assert!(h.source().starts_with(&before));
    let edited = h.apply(|ed, _, _| milktown::table::Table::current(&ed.doc).unwrap());
    assert_eq!(edited.rows[0], ["Cell", ""]);
    assert_eq!(edited.rows[1..], table.rows[1..]);
    h.key("cmd-z");
    h.key("cmd-z");
    assert_eq!(h.source(), before);
    h.pass("table_grid_above_the_caret_in_a_short_window_inserts_the_hovered_rows_and_columns");

    h.key("cmd-a");
    let code = "one\ntwo\nthree\n\n```rust\nfirst\n```\n\nend";
    h.text(code);
    let offset = code.find("first").unwrap();
    h.act(&format!("goto:{offset}"));
    h.act("language");
    h.key("cmd-a");
    h.text("p");
    h.text("yth");
    h.key("tab");
    assert_eq!(h.source(), code.replace("rust", "python"));
    h.key("cmd-z");
    assert_eq!(h.source(), code);
    h.pass("code_language_suggestions_near_the_window_bottom_apply_and_undo_only_the_name");
    h.key("cmd-/");
    h.act(&format!("goto:{offset}"));
    assert!(!h.apply(|ed, _, _| ed.disabled("language")));
    h.act("language");
    h.text("raw ");
    assert_eq!(h.source(), code.replace("first", "raw first"));
    h.key("cmd-z");
    assert_eq!(h.source(), code);
    h.pass("source_mode_keeps_keyboard_input_in_the_fence_when_no_language_control_is_drawn");
    h.apply(|_, w, _| w.remove_window());
    h.win = original;
    h.draw();
    Ok(())
}
