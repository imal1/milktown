use milktown::{
    document::{Document, ListStyle, Selection},
    markdown::BOLD,
};

#[test]
fn backspace_at_the_first_editable_character_peels_one_prefix() {
    for (source, expected) in [
        ("> 1. [x] 草稿", "> 草稿"),
        ("> > 草稿", "> 草稿"),
        ("  + 草稿", "  草稿"),
    ] {
        let mut doc = Document::new(source);
        doc.to(doc.len(), false);
        assert!(!doc.remove_prefix());
        doc.to(source.find('草').unwrap(), false);
        assert!(doc.remove_prefix());
        assert_eq!(doc.source(), expected);
        doc.input(None, "新");
        assert_eq!(doc.source(), expected.replace('草', "新草"));
        doc.undo(false);
        doc.undo(false);
        assert_eq!(doc.source(), source);
        assert!(!doc.dirty());
    }
    let mut table = Document::new("| 标题 |\n| --- |");
    table.to(2, false);
    assert!(!table.remove_prefix());
    assert_eq!(table.source(), "| 标题 |\n| --- |");
}

#[test]
fn surround_toggles_inner_and_outer_selections_and_empty_style_pairs() {
    let mut doc = Document::new("甲乙丙");
    doc.select(3..6);
    doc.surround("【", "】");
    assert_eq!(doc.source(), "甲【乙】丙");
    assert_eq!(doc.selected(), "乙");
    doc.surround("【", "】");
    assert_eq!(doc.source(), "甲乙丙");
    assert_eq!(doc.selected(), "乙");
    doc.undo(false);
    doc.select(3..12);
    doc.surround("【", "】");
    assert_eq!(doc.source(), "甲乙丙");
    assert_eq!(doc.selected(), "乙");

    doc.to(3, false);
    doc.toggle_inline(BOLD, "**", "**");
    assert_eq!(doc.source(), "甲****乙丙");
    doc.input(None, "新");
    assert_eq!(doc.source(), "甲**新**乙丙");
}

#[test]
fn pairing_surrounds_reverse_selections_but_does_not_split_words() {
    for (open, close) in [
        ("[", "]"),
        ("{", "}"),
        ("（", "）"),
        ("【", "】"),
        ("「", "」"),
        ("“", "”"),
        ("‘", "’"),
        ("'", "'"),
        ("\"", "\""),
    ] {
        let mut doc = Document::new("文中");
        doc.select(Selection {
            anchor: doc.len(),
            head: 0,
        });
        assert!(doc.pair(open, false));
        assert_eq!(doc.source(), format!("{open}文中{close}"));
        assert_eq!(doc.selected(), "文中");
        assert_eq!(doc.cursor(), open.len());
        doc.to(doc.sel.anchor, false);
        assert!(doc.pair(close, false));
        assert_eq!(doc.cursor(), doc.len());
        doc.undo(false);
        assert_eq!(doc.source(), "文中");
        assert!(!doc.dirty());
    }
    let mut doc = Document::new("find");
    doc.to(2, false);
    assert!(!doc.pair("[", false));
    doc.input(None, "[");
    assert_eq!(doc.source(), "fi[nd");
}

#[test]
fn forward_erase_stops_at_word_and_line_boundaries() {
    let mut doc = Document::new("  café!?\r\n\r\n末");
    let cr = "  café!?".len();
    assert_eq!(doc.step(cr + 1, false, false), cr);
    assert_eq!(doc.word(cr + 2), cr + 2..cr + 2);
    doc.erase(true, true, false);
    assert_eq!(doc.source(), "!?\r\n\r\n末");
    doc.erase(true, true, false);
    assert_eq!(doc.source(), "\r\n\r\n末");
    doc.erase(true, false, false);
    assert_eq!(doc.source(), "\r\n末");
    assert_eq!(doc.cursor(), 0);
}

#[test]
fn locking_a_saved_document_preserves_history_selection_and_line_endings() {
    let mut doc = Document::new("- [ ] **草稿**\r\n");
    doc.insert("第一段\r\n");
    doc.did_save();
    doc.select(Selection {
        anchor: doc.len(),
        head: 0,
    });
    let saved = doc.disk_text();
    let selection = doc.sel;
    doc.readonly = true;
    doc.undo(false);
    doc.clear_format();
    doc.toggle_inline(BOLD, "**", "**");
    doc.heading(|_| 2);
    doc.list_style(ListStyle::Ordered, "-");
    doc.task_status(Some(true));
    doc.indent(false, 2);
    doc.insert_paragraph(true, false);
    doc.enter(false, false, true);
    doc.footnote();
    doc.change_eol(false);
    assert_eq!(doc.sel, selection);
    assert_eq!(doc.disk_text(), saved);
    assert!(!doc.dirty());

    doc.readonly = false;
    doc.undo(false);
    assert_eq!(doc.disk_text(), "- [ ] **草稿**\r\n");
    doc.undo(true);
    assert!(!doc.can_undo(true));
    doc.undo(true);
    assert_eq!(doc.disk_text(), saved);
    assert!(!doc.dirty());
}

#[test]
fn footnote_uses_the_first_free_number_outside_code_and_reuses_blank_lines() {
    let source = "文[^1][^name]\r\n\r\n~~~md\r\n[^2]: 代码\r\n~~~\r\n\r\n";
    let mut doc = Document::new(source);
    doc.to("文".len(), false);
    doc.footnote();
    doc.input(None, "注释");
    assert_eq!(
        doc.source(),
        "文[^2][^1][^name]\r\n\r\n~~~md\r\n[^2]: 代码\r\n~~~\r\n\r\n[^2]: 注释\r\n"
    );
    doc.undo(false);
    doc.undo(false);
    assert_eq!(doc.source(), source);
    assert_eq!(doc.cursor(), "文".len());
}

#[test]
fn heading_level_and_new_paragraph_keep_tabs_and_adjacent_blocks() {
    let mut doc = Document::new("#\t甲\r\n## 乙\r\n正文");
    doc.heading(|_| 3);
    assert_eq!(doc.source(), "###\t甲\r\n## 乙\r\n正文");
    doc.did_save();
    doc.heading(|level| level);
    assert!(!doc.dirty());
    doc.to(doc.line_bounds(1).start, false);
    doc.insert_paragraph(true, false);
    doc.compose(None, "xin", None);
    doc.input(None, "新段");
    assert_eq!(doc.source(), "###\t甲\r\n\r\n新段\r\n\r\n## 乙\r\n正文");
    doc.undo(false);
    doc.undo(false);
    assert!(!doc.dirty());
}

#[test]
fn mixed_lists_preserve_existing_numbers_and_bullets() {
    let mut doc = Document::new("4. [x] one\r\n5. [ ] two\n三");
    doc.select(0..doc.line_bounds(1).end);
    doc.list_style(ListStyle::Task, "+");
    assert_eq!(doc.source(), "4. one\r\n5. two\n三");
    doc.select(0..doc.len());
    doc.list_style(ListStyle::Ordered, "+");
    assert_eq!(doc.source(), "4. one\r\n5. two\n6. 三");
    doc.undo(false);
    doc.undo(false);
    assert_eq!(doc.source(), "4. [x] one\r\n5. [ ] two\n三");

    let mut doc = Document::new("* one\n+ [x] two\n# 三");
    doc.select(0..doc.len());
    doc.list_style(ListStyle::Bullet, "-");
    assert_eq!(doc.source(), "* one\n+ two\n- # 三");
}

#[test]
fn quote_indentation_removes_a_tab_after_the_marker_and_skips_empty_rows() {
    let mut doc = Document::new("> \t甲\n\n> 乙\r\n尾");
    doc.select(Selection {
        anchor: doc.len(),
        head: 0,
    });
    doc.indent(true, 4);
    assert_eq!(doc.source(), "> 甲\n\n> 乙\r\n尾");
    doc.indent(false, 0);
    assert_eq!(doc.source(), "> \t甲\n\n> \t乙\r\n\t尾");
    doc.undo(false);
    doc.undo(false);
    assert_eq!(doc.selected(), "> \t甲\n\n> 乙\r\n尾");
    assert_eq!(doc.cursor(), 0);
}

#[test]
fn list_return_reuses_an_indented_empty_line_and_keeps_lazy_continuations() {
    for (source, expected) in [
        ("7. 甲\r\n   ", "7. 甲\r\n8. "),
        ("7. 甲\r\n 乙", "7. 甲\r\n 乙\r\n8. "),
    ] {
        let mut doc = Document::new(source);
        doc.to(doc.len(), false);
        doc.enter(false, false, true);
        assert_eq!(doc.source(), expected);
        doc.undo(false);
        assert_eq!(doc.source(), source);
    }

    let mut doc = Document::new("  - 甲");
    doc.to(0, false);
    doc.enter(false, false, false);
    assert_eq!(doc.source(), "\n\n  - 甲");
    doc.to(doc.len(), false);
    doc.enter(false, true, false);
    assert_eq!(doc.source(), "\n\n  - 甲\n");
}

#[test]
fn mixed_styles_wrap_plain_text_and_only_the_selected_table_cells() {
    let source = "**甲**\r\n\r\n乙\n丙  \n\n| A | B | C |\n|---|---|---|";
    let mut doc = Document::new(source);
    doc.select(0..source.find(" B").unwrap() + 2);
    doc.toggle_inline(BOLD, "**", "**");
    assert_eq!(
        doc.source(),
        "**甲**\r\n\r\n**乙\n丙**  \n\n| **A** | **B** | C |\n|---|---|---|"
    );
    doc.undo(false);
    assert_eq!(doc.source(), source);
    let spaces = source.find("  ").unwrap();
    doc.select(spaces..spaces + 2);
    doc.toggle_inline(BOLD, "**", "**");
    assert_eq!(doc.selected(), "  ");
    assert!(!doc.dirty());
}

#[test]
fn clear_multiline_formatting_and_padded_comments_preserves_reference_definitions() {
    let source = "**甲\r\n乙** <!-- 注释 -->\r\n\r\n[ref]: <./a b.md>\r\n";
    let mut doc = Document::new(source);
    doc.select(0..doc.len());
    doc.clear_format();
    assert_eq!(doc.source(), "甲\r\n乙 注释\r\n\r\n[ref]: <./a b.md>\r\n");
    doc.undo(false);
    assert_eq!(doc.selected(), source);
    let gap = source.find("<!--").unwrap();
    doc.select(gap - 1..gap);
    doc.clear_format();
    assert_eq!(doc.source(), source);
    assert!(!doc.dirty());
}

#[test]
fn partial_style_removal_preserves_a_backward_selection_before_the_reopened_style() {
    let mut doc = Document::new("**甲乙丙**");
    doc.select(Selection { anchor: 5, head: 2 });
    doc.clear_format();
    assert_eq!(doc.source(), "甲**乙丙**");
    assert_eq!(doc.selected(), "甲");
    assert_eq!(doc.cursor(), 0);
    doc.undo(false);
    doc.toggle_inline(BOLD, "**", "**");
    assert_eq!(doc.source(), "甲**乙丙**");
    assert_eq!(doc.selected(), "甲");
    doc.input(None, "新");
    assert_eq!(doc.source(), "新**乙丙**");
}
