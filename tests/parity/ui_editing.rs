use super::*;
use gpui::{Bounds, EntityInputHandler};

pub(super) fn exercise(h: &mut Harness) {
    h.text("before label after");
    h.act("goto:8");
    h.key("cmd-d");
    assert_eq!(h.selected(), "label");
    h.act("link-ref");
    h.text("chapter.md");
    assert_eq!(h.source(), "before \n[label]: chapter.md\n after");
    h.key("cmd-z");
    h.key("cmd-z");
    assert_eq!(h.source(), "before label after");
    assert_eq!(h.selected(), "label");
    h.pass("reference_definition_from_midline_selection_keeps_both_neighboring_fragments");
    find_and_edit(h);
    word_removal(h);
    code_fields(h);
    code_language(h);
    code_indentation(h);
    links(h);
    h.act("set:emoji:true");
    replace(h, ":unknown_emoji_name");
    h.key("escape");
    h.key("enter");
    h.text("next");
    assert_eq!(h.source(), ":unknown_emoji_name\n\nnext");
    h.pass("an_unmatched_emoji_prefix_leaves_return_available_for_the_next_paragraph");
    replace(h, "");
}
fn replace(h: &mut Harness, text: &str) {
    h.key("cmd-down");
    h.key("cmd-a");
    h.text(text);
    assert_eq!(h.source(), text);
}

fn find_and_edit(h: &mut Harness) {
    replace(h, "leaf two leaf");
    h.key("cmd-up");
    h.key("cmd-f");
    h.text("leaf");
    assert_eq!(h.selected(), "leaf");
    h.key("tab");
    h.text("first");
    assert_eq!(h.source(), "first two leaf");
    h.key("cmd-g");
    h.text("last");
    assert_eq!(h.source(), "first two last");
    h.key("escape");
    h.key("cmd-z");
    assert_eq!(h.source(), "first two leaf");
    h.pass("tab_from_find_returns_to_the_document_and_typing_refreshes_match_offsets");

    replace(h, "# Heading\nlast\ntail");
    h.key("cmd-up");
    h.key("left");
    h.text("First ");
    assert_eq!(h.source(), "# First Heading\nlast\ntail");
    h.key("cmd-z");
    h.act("goto:11");
    h.key("cmd-l");
    assert_eq!(h.selected(), "last");
    h.key("backspace");
    h.text("!");
    assert_eq!(h.source(), "# Heading!\n\ntail");
    h.pass("left_stops_after_hidden_heading_marker_and_backspace_skips_paragraph_separator");
}

fn word_removal(h: &mut Harness) {
    let grid = "| English | 中文 |\n| --- | --- |\n| alpha beta | 示例 |";
    replace(h, grid);
    let first = grid.find("alpha").unwrap();
    let end = grid.find("beta").unwrap() + 4;
    h.act(&format!("goto:{first}"));
    h.key("alt-backspace");
    assert_eq!(h.source(), grid);
    h.key("alt-delete");
    assert_eq!(h.source(), grid.replace("alpha beta", " beta"));
    h.key("cmd-z");
    h.act(&format!("goto:{end}"));
    h.key("alt-delete");
    assert_eq!(h.source(), grid);
    h.key("alt-backspace");
    assert_eq!(h.source(), grid.replace("alpha beta", "alpha "));
    h.key("cmd-z");
    assert_eq!(h.source(), grid);
    h.pass("option_delete_in_both_directions_stops_at_table_cell_edges_and_undo_keeps_pipes");

    let long = format!("{grid}\n\n{}", "more text\n\n".repeat(60));
    replace(h, &long);
    h.act(&format!("goto:{first}"));
    h.key("cmd-d");
    assert_eq!(h.selected(), "alpha");
    let offset = grid[..first].encode_utf16().count();
    let y = |h: &mut Harness| {
        h.apply(|ed, w, cx| {
            ed.bounds_for_range(offset..offset + 5, Bounds::default(), w, cx)
                .unwrap()
                .origin
                .y
        })
    };
    let initial = y(h);
    assert!(initial > px(0.));
    pointer::wheel(h, 460., 280., -1600.);
    assert!(y(h) < px(0.));
    pointer::wheel(h, 460., 280., 1600.);
    assert!((f32::from(y(h)) - f32::from(initial)).abs() < 0.01);
    assert_eq!(h.selected(), "alpha");
    h.text("one");
    assert_eq!(h.source(), long.replace("alpha", "one"));
    h.key("cmd-z");
    assert_eq!(h.source(), long);
    h.pass("scrolling_an_active_table_out_of_view_and_back_keeps_the_selected_cell_text_editable");
}

fn code_fields(h: &mut Harness) {
    let body = "```rust\nfirst\nsecond\nthird\n```\n\nafter";
    replace(h, body);
    h.act("goto:11");
    let gutter = |h: &mut Harness, line: usize, shift: bool| {
        let r = h.apply(|ed, _, _| {
            ed.page
                .art
                .iter()
                .filter(|a| a.action.as_deref() == Some("code-gutter"))
                .nth(line)
                .unwrap()
                .rect
        });
        h.click(r.right() - 2., r.y + 40., shift);
    };
    gutter(h, 2, false);
    assert_eq!(h.selected(), "third");
    gutter(h, 0, true);
    assert_eq!(h.selected(), "first\nsecond\n");
    h.text("start\n");
    assert_eq!(h.source(), "```rust\nstart\nthird\n```\n\nafter");
    h.key("cmd-z");
    assert_eq!(h.source(), body);
    h.pass("reverse_shift_click_in_code_gutter_extends_to_the_beginning_of_the_earlier_line");

    h.apply(|ed, w, cx| ed.set_selected_text_range(0..5, w, cx));
    h.draw();
    assert_eq!(h.selected(), "```ru");
    h.act("language");
    h.key("down");
    h.key("cmd-a");
    h.text("pyth");
    let label = h.apply(|ed, _, _| {
        ed.page
            .art
            .iter()
            .find(|a| a.action.as_deref() == Some("language"))
            .unwrap()
            .rect
    });
    h.click(label.x + 18., label.bottom() + 48., false);
    assert_eq!(h.source(), body.replace("rust", "python"));
    assert_eq!(h.selected(), "```python");
    h.key("cmd-z");
    assert_eq!(h.source(), body);
    h.pass("clicking_a_language_suggestion_moves_an_overlapping_selection_to_the_new_name");

    let long = format!("```text\n{}\n```\n\nend", "word ".repeat(70));
    replace(h, &long);
    h.act("goto:32");
    let rows = |h: &mut Harness| {
        h.apply(|ed, _, _| ed.page.rows.iter().filter(|r| r.logical == 1).count())
    };
    assert!(rows(h) > 1);
    h.act("wrap-code");
    assert_eq!(rows(h), 1);
    h.key("cmd-right");
    let bounds = |h: &mut Harness| {
        h.apply(|ed, w, cx| {
            ed.bounds_for_range(8..12, Bounds::default(), w, cx)
                .unwrap()
        })
    };
    assert!(bounds(h).origin.x < px(0.));
    h.key("cmd-left");
    assert!(bounds(h).origin.x >= px(0.));
    h.act("wrap-code");
    assert!(rows(h) > 1);
    assert_eq!(h.source(), long);
    h.pass("code_wrap_toggle_and_horizontal_navigation_keep_the_first_word_reachable");
}

fn code_language(h: &mut Harness) {
    h.act("set:codeLang:rust");
    h.act("set:codeApply:Markdown");
    replace(h, "```");
    h.key("enter");
    assert_eq!(h.source(), "```rust\n\n```");
    h.key("cmd-backspace");
    assert_eq!(h.source(), "```rust\n\n```");
    h.text("abcd");
    h.key("backspace");
    assert_eq!(h.source(), "```rust\nabc\n```");
    h.key("cmd-z");
    assert_eq!(h.source(), "```rust\nabcd\n```");
    h.pass("editing_the_body_keeps_the_automatic_code_language_on_deletion_and_undo");

    let fence = "```rust\n```\n\nother";
    h.key("cmd-a");
    h.key("cmd-a");
    h.text(fence);
    assert_eq!(h.source(), fence);
    h.act("goto:3");
    h.key("cmd-a");
    assert!(h.selected().is_empty());
    h.key("cmd-a");
    assert_eq!(h.selected(), fence);
    h.text("replaced");
    assert_eq!(h.source(), "replaced");
    h.pass("select_all_in_an_empty_fence_targets_its_body_before_the_document");
}

fn code_indentation(h: &mut Harness) {
    h.act("set:autoIndent:true");
    h.act("set:codeIndent:0");
    for (lang, left, right, inserted) in [
        ("rust", r#"let a = "a\"b"; ["#, "]", "\n\t\n"),
        ("rust", "  call(", ")", "\n  \t\n  "),
        ("python", "if ready:", "", "\n\t"),
        ("yaml", "  # example:", "", "\n  "),
        ("rust", "  // example {", "", "\n  "),
        ("rust", r#"let s = "open {"#, "", "\n"),
    ] {
        let prefix = format!("```{lang}\n{left}");
        let suffix = format!("{right}\n```\n\nEnd");
        let original = format!("{prefix}{suffix}");
        replace(h, &original);
        h.act(&format!("goto:{}", prefix.len()));
        h.key("enter");
        assert_eq!(h.source(), format!("{prefix}{inserted}{suffix}"), "{left}");
        h.key("cmd-z");
        assert_eq!(h.source(), original);
    }
    h.pass("code_return_indents_pairs_and_python_but_not_comments_or_unfinished_strings");

    let python = "```python\nif ok:\n     pass\n\t  done()\n```\n\nEnd";
    replace(h, python);
    h.act("goto:11");
    h.act("indent-code");
    assert_eq!(h.selected(), "if ok:\n\t pass\n\t  done()");
    h.act("set:codeIndent:2");
    h.act("indent-code");
    assert_eq!(h.selected(), "if ok:\n     pass\n      done()");
    h.key("cmd-z");
    h.key("cmd-z");
    assert_eq!(h.source(), python);
    h.pass("reindent_python_preserves_columns_when_converting_mixed_tabs_and_spaces");

    let rust = "```rust\nfn f() {\nlet s = \"a\\\"}\"; // {\ncall();\n}\n```\n\nEnd";
    replace(h, rust);
    h.act("goto:10");
    h.act("indent-code");
    assert_eq!(
        h.source(),
        rust.replace("let s", "  let s")
            .replace("call();", "  call();")
    );
    h.key("cmd-z");
    assert_eq!(h.source(), rust);
    h.act("set:autoIndent:false");
    h.act(&format!("goto:{}", rust.find('{').unwrap() + 1));
    h.key("enter");
    assert_eq!(h.source(), rust.replace("f() {", "f() {\n"));
    h.key("cmd-z");
    h.act("set:autoIndent:true");
    assert_eq!(h.source(), rust);
    h.pass(
        "escaped_quotes_and_line_comments_do_not_change_code_depth_and_auto_indent_can_be_disabled",
    );
}

fn links(h: &mut Harness) {
    let document = "[missing][nowhere]\n\n[existing](sample.md)";
    replace(h, document);
    h.act("goto:4");
    assert!(h.apply(|ed, _, _| ed.disabled("copy-link")));
    h.act(&format!("goto:{}", document.find("existing").unwrap() + 3));
    assert!(!h.apply(|ed, _, _| ed.disabled("edit-link")));
    h.act("copy-link");
    assert_eq!(copied(), "sample.md");
    h.click(182., 685., false);
    h.apply(|ed, _, _| {
        assert_eq!(ed.active_dialog().map(|d| d.1), Some("Go to Line"));
        assert!(ed.disabled("edit-link"));
    });
    h.key("cmd-a");
    h.text("1");
    h.key("shift-enter");
    h.act("bold");
    assert_eq!(h.source(), document);
    h.key("enter");
    h.key("cmd-l");
    assert_eq!(h.selected(), "[missing][nowhere]");
    h.pass("link_commands_require_a_resolved_link_and_are_disabled_during_line_entry");
    let original = h.apply(|ed, _, _| ed.is_checked("last-line"));
    h.act("last-line");
    assert_eq!(h.apply(|ed, _, _| ed.is_checked("last-line")), !original);
    assert_eq!(h.source(), document);
    h.act("last-line");
    assert_eq!(h.apply(|ed, _, _| ed.is_checked("last-line")), original);
    h.pass("toggling_final_newline_changes_the_menu_checkmark_without_modifying_the_draft");
}
