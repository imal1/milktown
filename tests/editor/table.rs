use milktown::{
    document::{Document, Selection},
    table::{Align, Table, TableOp},
};

#[test]
fn edge_navigation_skips_alignment_rows_and_stops_at_document_boundaries() {
    let raw = "| Head | End |\r\n| --- | --- |\n| 甲 | 乙 |";
    let mut doc = Document::new(raw);
    let first = raw.find("Head").unwrap();
    let last_header = raw.find("End").unwrap() + 3;
    let first_body = raw.find('甲').unwrap();
    let end = raw.find('乙').unwrap() + "乙".len();
    for (position, right, expected) in [
        (first, false, first),
        (last_header, true, first_body),
        (first_body, false, last_header),
        (end, true, end),
    ] {
        doc.to(position, false);
        assert_eq!(Table::edge(&doc, right), Some(expected));
    }
    assert_eq!(doc.content_position(raw.find("---").unwrap()), first_body);
    let header = Document::new("| Head | End |\r\n| --- | --- |");
    assert_eq!(
        header.content_position(raw.find("---").unwrap()),
        last_header
    );

    let text = format!("前\n{raw}\r\n尾");
    let mut doc = Document::new(&text);
    doc.to(text.find("Head").unwrap(), false);
    assert_eq!(Table::edge(&doc, false), Some("前".len()));
    doc.to(text.find('乙').unwrap() + "乙".len(), false);
    assert_eq!(Table::edge(&doc, true), text.find('尾'));
}

#[test]
fn alignment_keeps_reverse_selection_across_the_separator_and_identical_rules_are_noops() {
    let raw = "| A | B |\r\n| --- | - |\n| 甲 | 乙 |";
    let mut doc = Document::new(raw);
    let selection = Selection {
        anchor: raw.find('乙').unwrap(),
        head: raw.find('B').unwrap(),
    };
    doc.select(selection);
    assert!(Table::align_column(&mut doc, 1, Align::Center));
    assert_eq!(doc.source(), "| A | B |\r\n| --- | :---: |\n| 甲 | 乙 |");
    assert_eq!(doc.selected(), "B |\r\n| --- | :---: |\n| 甲 | ");
    assert_eq!(doc.cursor(), selection.head);
    assert!(!Table::align_column(&mut doc, 1, Align::Center));
    doc.undo(false);
    assert_eq!(doc.sel, selection);
    assert_eq!(doc.source(), raw);
    assert!(!doc.dirty());
}

#[test]
fn stale_column_commands_do_not_write_to_a_smaller_table_or_the_next_paragraph() {
    let raw = "A|B|C\n---|---|---\n1|2|3\n\ntail";
    let mut doc = Document::new(raw);
    doc.to(raw.find('C').unwrap(), false);
    assert!(Table::apply(&mut doc, TableOp::DeleteCol));
    let remaining = doc.sel;
    Table::jump(&mut doc, 0, 0, 2, true);
    assert_eq!(doc.sel, remaining);
    assert!(!Table::align_column(&mut doc, 2, Align::Right));
    assert!(!Table::reorder(&mut doc, true, 2, 0));
    assert_eq!(doc.source(), "A|B\n---|---\n1|2\n\ntail");
    doc.undo(false);
    doc.readonly = true;
    assert!(!Table::align_column(&mut doc, 1, Align::Right));
    assert!(!Table::reorder(&mut doc, false, 0, 1));
    doc.readonly = false;
    doc.to(doc.len(), false);
    assert!(!Table::align_column(&mut doc, 1, Align::Right));
    assert!(!Table::reorder(&mut doc, true, 1, 0));
    assert_eq!(doc.source(), raw);
    assert!(!doc.dirty());
}

#[test]
fn header_completion_rejects_selected_or_incomplete_headers_and_respects_the_column_limit() {
    let mut doc = Document::new("| A | B |");
    doc.select(0..doc.len());
    assert!(!Table::complete_header(&mut doc));
    assert_eq!(doc.selected(), "| A | B |");
    for raw in ["|".to_string(), format!("|{}", " A |".repeat(101))] {
        let mut doc = Document::new(&raw);
        doc.to(doc.len(), false);
        assert!(!Table::complete_header(&mut doc));
        assert_eq!(doc.source(), raw);
        assert!(!doc.dirty());
    }
    let mut doc = Document::new("| A | B |");
    doc.to(doc.len(), false);
    assert!(Table::complete_header(&mut doc));
    doc.input(None, "甲");
    assert_eq!(Table::current(&doc).unwrap().rows[1], ["甲", ""]);
}

#[test]
fn spreadsheet_limit_pastes_too_wide_rows_as_text_in_one_cell() {
    let source = "| A | B |\n|---|---|\n| 甲 | 乙 |";
    // The paste starts at column two. Exactly 99 incoming columns still fit.
    let mut doc = Document::new(source);
    Table::jump(&mut doc, 0, 1, 1, true);
    let fits = format!("{}Z", "v\t".repeat(98));
    assert!(Table::paste(&mut doc, &fits));
    let table = Table::current(&doc).unwrap();
    assert_eq!(table.rows[1].len(), 100);
    assert_eq!(table.rows[1][0], "甲");
    assert_eq!(table.rows[1][99], "Z");
    doc.undo(false);
    assert_eq!(doc.source(), source);

    for count in [100, 101, 102] {
        let mut doc = Document::new(source);
        Table::jump(&mut doc, 0, 1, 1, true);
        let data = format!("{}Z", "v\t".repeat(count - 1));
        assert!(Table::paste(&mut doc, &data));
        assert_eq!(doc.source(), source.replace('乙', &data));
        doc.undo(false);
        assert_eq!(doc.source(), source);
        assert_eq!(doc.selected(), "乙");
    }
}

#[test]
fn paste_across_cells_escapes_pipes_and_trailing_slashes_without_eating_the_separator() {
    let raw = "|A|B|\r\n|-|:-:|\n|C|D|";
    let mut doc = Document::new(raw);
    let start = raw.find('B').unwrap();
    let end = raw.find('D').unwrap();
    doc.select(start..end);
    assert!(Table::paste(&mut doc, "甲|乙\\"));
    assert_eq!(doc.source(), "|A|甲\\|乙\\\\|\r\n|-|:-:|\n||D|");
    doc.input(None, "!");
    assert_eq!(doc.source(), "|A|甲\\|乙\\\\!|\r\n|-|:-:|\n||D|");
    doc.undo(false);
    doc.undo(false);
    assert_eq!(doc.source(), raw);
    assert_eq!(doc.sel.range(), start..end);
    doc.select(0..doc.len());
    assert!(!Table::paste(&mut doc, "x\ty"));
    assert_eq!(doc.selected(), raw);
}

#[test]
fn deleting_the_last_row_or_column_removes_only_the_table() {
    let raw = "前\r\nA|B\n---|---\r\nx|y\n后";
    let mut doc = Document::new(raw);
    doc.to(raw.find('A').unwrap(), false);
    assert!(Table::apply(&mut doc, TableOp::DeleteCol));
    assert_eq!(doc.source(), "前\r\n|B|\n|---|\r\n|y|\n后");
    assert!(Table::apply(&mut doc, TableOp::DeleteCol));
    assert_eq!(doc.source(), "前\r\n\n后");
    doc.undo(false);
    doc.undo(false);
    assert_eq!(doc.source(), raw);

    doc.to(raw.find('y').unwrap(), false);
    assert!(Table::apply(&mut doc, TableOp::DeleteRow));
    assert_eq!(doc.source(), "前\r\nA|B\n---|---\n后");
    assert!(Table::apply(&mut doc, TableOp::DeleteRow));
    assert_eq!(doc.source(), "前\r\n\n后");
    doc.undo(false);
    doc.undo(false);
    assert_eq!(doc.source(), raw);
}

#[test]
fn tab_at_the_end_adds_one_row_and_shift_tab_at_the_start_keeps_the_header_selected() {
    let source = "| A | B |\r\n| --- | --- |\r\n| 甲 | 乙 |";
    let mut doc = Document::new(source);
    assert!(Table::apply(&mut doc, TableOp::Previous));
    assert_eq!(doc.selected(), "A");
    assert!(!doc.dirty());

    Table::jump(&mut doc, 0, 1, 1, false);
    assert!(Table::apply(&mut doc, TableOp::Next));
    doc.input(None, "丙");
    assert_eq!(doc.source(), format!("{source}\r\n| 丙 |  |"));
    doc.undo(false);
    doc.undo(false);
    assert_eq!(doc.source(), source);
    let end = source.find('乙').unwrap() + "乙".len();
    assert_eq!(doc.cursor(), end);
    Table::jump(&mut doc, 0, 2, 0, true);
    assert_eq!(doc.cursor(), end);
    assert_eq!(doc.selected(), "");
}

#[test]
fn changes_after_the_last_cell_of_a_short_row_preserve_its_original_bytes() {
    let source = "| A | B | C |\n| --- | --- | ---: |\n| 一 |\n| 1 | 2 | 3 |";
    let mut doc = Document::new(source);
    for (op, expected) in [
        (TableOp::ColAfter, "| A | B | C |  |"),
        (TableOp::DeleteCol, "| A | B |"),
        (TableOp::Left, "| A | C | B |"),
    ] {
        Table::jump(&mut doc, 0, 0, 2, false);
        assert!(Table::apply(&mut doc, op));
        assert_eq!(doc.source().lines().next(), Some(expected));
        assert_eq!(doc.source().lines().nth(2), Some("| 一 |"));
        doc.undo(false);
        assert_eq!(doc.source(), source);
    }
    Table::jump(&mut doc, 0, 0, 2, false);
    assert!(Table::apply(&mut doc, TableOp::Alignment(Align::Right)));
    assert_eq!(doc.source(), source);
    assert!(!doc.can_undo(false));
}

#[test]
fn empty_cell_input_keeps_full_width_spaces_and_cancelled_input_leaves_no_trailing_cells() {
    let source = "| A | B |\n|---|---|\n|　|";
    let mut doc = Document::new(source);
    Table::jump(&mut doc, 0, 1, 0, true);
    doc.input(None, "新");
    assert_eq!(doc.source(), "| A | B |\n|---|---|\n|新　|");
    doc.undo(false);
    Table::jump(&mut doc, 0, 1, 1, false);
    doc.compose(None, "", None);
    assert_eq!(doc.source(), source);
    assert!(!doc.dirty());
    assert!(!doc.can_undo(false));
}
