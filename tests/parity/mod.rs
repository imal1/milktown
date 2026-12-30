//! Editing contracts in docs/菜单核对.md and docs/功能对照.md.
use super::{Editor, Harness, Start, px, size};
use gpui::{AppContext, Bounds, EntityInputHandler, MouseButton, point};
use milktown::mac;
use serde_json::json;

mod files;
pub(crate) mod files_picker;
pub(crate) mod layout;
mod lookup;
mod media;
mod navigation;
mod settings;
mod transfer;
mod ui;
pub(crate) mod updates;
mod viewport;

pub(super) fn run(h: &mut Harness, home: &std::path::Path) -> anyhow::Result<()> {
    let previous = h.win;
    h.win = h.cx.open_window(size(px(960.), px(700.)), |w, app| {
        app.new(|cx| Editor::new(Start::Blank, w, cx))
    })?;
    h.draw();
    media::exercise(h, home)?;
    ui::exercise(h, home)?;
    layout::exercise(h, home)?;
    updates::exercise(h, home)?;
    transfer::exercise(h, home)?;
    inline_styles(h);
    paragraphs(h);
    block_commands(h);
    selection_commands(h);
    ime_range_and_drag(h);
    punctuation_and_find(h);
    table_commands(h);
    context_tools(h);
    links_and_read_only(h);
    lookup::exercise(h);
    viewport::exercise(h);
    navigation::exercise(h, home)?;
    settings::exercise(h, home)?;
    files::exercise(h, home)?;
    window_commands(h);
    h.key("cmd-w");
    h.apply(|ed, w, cx| ed.command("secondary", w, cx));
    h.win = previous;
    Ok(())
}

fn inline_styles(h: &mut Harness) {
    h.text("中文🍃");
    for (key, expected) in [
        ("cmd-b", "**中文🍃**"),
        ("cmd-i", "*中文🍃*"),
        ("cmd-u", "<u>中文🍃</u>"),
        ("cmd-shift-`", "`中文🍃`"),
        ("ctrl-m", "$中文🍃$"),
        ("ctrl-shift-`", "~~中文🍃~~"),
        ("cmd-shift-h", "==中文🍃=="),
        ("cmd-shift-/", "<!-- 中文🍃 -->"),
    ] {
        h.key("cmd-a");
        h.key(key);
        assert_eq!(h.source(), expected, "{key}");
        assert_eq!(h.selected(), "中文🍃", "{key}");
        h.key("cmd-z");
        assert_eq!(h.source(), "中文🍃", "{key}");
    }
    h.pass("inline_shortcuts_preserve_unicode_selection_and_undo");
}

fn paragraphs(h: &mut Harness) {
    h.key("cmd-a");
    h.text("章\r\n\r\n正文");
    h.key("cmd-up");
    for (key, expected) in [
        ("cmd-1", "# 章"),
        ("cmd-2", "## 章"),
        ("cmd-3", "### 章"),
        ("cmd-4", "#### 章"),
        ("cmd-5", "##### 章"),
        ("cmd-6", "###### 章"),
        ("cmd--", "章"),
        ("cmd-=", "###### 章"),
        ("cmd-=", "##### 章"),
        ("cmd-0", "章"),
    ] {
        h.key(key);
        assert_eq!(h.source(), format!("{expected}\r\n\r\n正文"), "{key}");
    }
    h.act("set:headingStyle:setext");
    h.key("cmd-2");
    assert_eq!(h.source(), "章\r\n---\r\n\r\n正文");
    h.key("cmd-z");
    h.act("set:headingStyle:atx");
    h.key("cmd-down");
    h.key("cmd-shift-enter");
    h.text("中间");
    assert_eq!(h.source(), "章\r\n\r\n中间\n\n正文");
    h.key("cmd-enter");
    h.text("补充");
    assert_eq!(h.source(), "章\r\n\r\n中间\n\n补充\n\n正文");
    h.pass("heading_levels_and_insert_paragraph_preserve_neighbor_line_endings");

    h.key("cmd-a");
    h.text("甲\n乙");
    for (key, expected) in [
        ("cmd-alt-o", "1. 甲\n2. 乙"),
        ("cmd-alt-x", "1. [ ] 甲\n2. [ ] 乙"),
        ("ctrl-x", "1. [x] 甲\n2. [x] 乙"),
        ("cmd-alt-o", "- [x] 甲\n- [x] 乙"),
        ("cmd-alt-u", "- 甲\n- 乙"),
        ("cmd-alt-u", "甲\n乙"),
        ("cmd-alt-q", "> 甲\n> 乙"),
        ("cmd-alt-q", "甲\n乙"),
    ] {
        h.key("cmd-a");
        h.key(key);
        assert_eq!(h.source(), expected, "{key}");
    }
    h.key("cmd-down");
    h.key("ctrl-x");
    assert_eq!(h.source(), "甲\n- [ ] 乙");
    h.act("list-menu");
    h.key("enter");
    assert_eq!(h.source(), "甲\n乙");
    h.pass("list_numbering_and_quote_toggles_keep_task_status");
}

fn block_commands(h: &mut Harness) {
    h.key("cmd-a");
    h.text("甲\n乙");
    for (id, expected) in [
        ("alert-NOTE", "> [!NOTE]\n> 甲\n> 乙"),
        ("alert-TIP", "> [!TIP]\n> 甲\n> 乙"),
        ("alert-IMPORTANT", "> [!IMPORTANT]\n> 甲\n> 乙"),
        ("alert-WARNING", "> [!WARNING]\n> 甲\n> 乙"),
        ("alert-CAUTION", "> [!CAUTION]\n> 甲\n> 乙"),
        ("html-block", "<div>\n甲\n乙\n</div>"),
    ] {
        h.key("cmd-a");
        h.act(id);
        assert_eq!(h.source(), expected, "{id}");
        h.key("cmd-z");
        assert_eq!(h.source(), "甲\n乙");
    }
    h.key("cmd-up");
    h.act("yaml");
    h.text("title: 示例");
    h.act("yaml");
    h.text("author: A\n");
    assert_eq!(h.source(), "---\nauthor: A\ntitle: 示例\n---\n甲\n乙");
    h.key("cmd-down");
    h.act("toc");
    h.text("后文");
    assert_eq!(
        h.source(),
        "---\nauthor: A\ntitle: 示例\n---\n甲\n乙\n[TOC]\n后文"
    );
    h.key("cmd-a");
    h.key("cmd-alt--");
    assert_eq!(h.source(), "***\n");
    h.text("标题");
    h.key("cmd-alt--");
    assert_eq!(h.source(), "***\n标题\n\n---\n");
    h.pass("five_callouts_html_yaml_toc_and_rules_keep_block_boundaries");

    h.key("cmd-a");
    h.text("文本[^1]\n\n[^1]: 已有\n\n[1]: /local\n\n");
    h.act("link-ref");
    h.text("/next");
    assert_eq!(
        h.source(),
        "文本[^1]\n\n[^1]: 已有\n\n[1]: /local\n\n[2]: /next"
    );
    h.key("cmd-up");
    h.key("right");
    h.key("ctrl-alt-f");
    h.text("新增");
    assert_eq!(
        h.source(),
        "文[^2]本[^1]\n\n[^1]: 已有\n\n[1]: /local\n\n[2]: /next\n\n[^2]: 新增"
    );
    h.pass("link_reference_and_footnote_preserve_prior_definitions_and_focus_new_value");
}

fn selection_commands(h: &mut Harness) {
    const TEXT: &str = "one **two**\r\nthird\r\n\r\n末尾";
    h.key("cmd-a");
    h.text(TEXT);
    for (command, selected) in [
        ("cmd-d", "two"),
        ("cmd-l", "one **two**"),
        ("cmd-e", "one **two**\r\nthird"),
    ] {
        h.act("goto:7");
        h.key(command);
        assert_eq!(h.selected(), selected, "{command}");
    }
    h.act("goto:7");
    h.act("select-style");
    assert_eq!(h.selected(), "**two**");
    h.act("delete-selection");
    assert_eq!(h.source(), "one \r\nthird\r\n\r\n末尾");
    h.key("cmd-z");
    assert_eq!(h.selected(), "**two**");
    for (cmd, expected) in [
        ("delete-style", "one \r\nthird\r\n\r\n末尾"),
        ("delete-block", "\r\n\r\n末尾"),
        ("clear", "one two\r\nthird\r\n\r\n末尾"),
    ] {
        h.act("goto:7");
        h.act(cmd);
        assert_eq!(h.source(), expected, "{cmd}");
        h.key("cmd-z");
        assert_eq!(h.source(), TEXT, "{cmd}");
    }
    h.act("goto:1");
    h.key("cmd-shift-d");
    assert_eq!(h.source(), " **two**\r\nthird\r\n\r\n末尾");
    h.key("cmd-z");
    h.key("cmd-d");
    h.key("cmd-shift-d");
    assert_eq!(h.source(), " **two**\r\nthird\r\n\r\n末尾");
    h.key("cmd-z");
    h.key("cmd-up");
    h.key("cmd-shift-backspace");
    assert_eq!(h.source(), "third\r\n\r\n末尾");
    h.key("cmd-down");
    h.key("cmd-alt-shift-l");
    assert_eq!(h.source(), "third\r\n");
    h.key("cmd-z");
    h.key("cmd-z");
    assert_eq!(h.source(), TEXT);
    h.pass("word_style_line_and_block_ranges_delete_exact_bytes_and_undo");

    h.act("goto:15");
    h.key("cmd-delete");
    assert_eq!(h.source(), "one **two**\r\nth\r\n\r\n末尾");
    h.key("cmd-z");
    h.act("goto:2");
    h.key("cmd-d");
    h.key("cmd-backspace");
    assert_eq!(h.source(), " **two**\r\nthird\r\n\r\n末尾");
    h.key("cmd-z");
    h.key("cmd-alt-g");
    h.text("2");
    h.key("enter");
    h.text("第");
    assert_eq!(h.source(), "one **two**\r\n第third\r\n\r\n末尾");
    h.key("cmd-z");
    h.act("lf");
    assert_eq!(h.source(), "one **two**\nthird\n\n末尾");
    h.act("crlf");
    assert_eq!(h.source(), TEXT);
    h.key("cmd-z");
    assert_eq!(h.source(), "one **two**\nthird\n\n末尾");
    h.pass("line_jump_and_line_ending_changes_do_not_reformat_markdown");
}

fn ime_range_and_drag(h: &mut Harness) {
    h.key("cmd-a");
    h.text("甲🍃e\u{301}\nrow two\nend");
    h.apply(|ed, w, cx| {
        assert_eq!(ed.text_length_utf16(w, cx), Some(17));
        let mut actual = None;
        assert_eq!(
            ed.text_for_range(1..5, &mut actual, w, cx).as_deref(),
            Some("🍃e\u{301}")
        );
        assert_eq!(actual, Some(1..5));
        ed.set_selected_text_range(1..5, w, cx);
    });
    h.draw();
    assert_eq!(h.selected(), "🍃e\u{301}");
    h.apply(|ed, w, cx| {
        let rects = ed.selection_bounds_for_range(1..13, Bounds::default(), w, cx);
        assert!(rects.len() >= 2 && rects[0].origin.y < rects.last().unwrap().origin.y);
        let hit = point(rects[0].origin.x + px(0.5), rects[0].origin.y + px(4.));
        assert_eq!(ed.character_index_for_point(hit, w, cx), Some(1));
        ed.replace_and_mark_text_in_range(None, "hai", Some(3..3), w, cx);
        assert_eq!(ed.marked_text_range(w, cx), Some(1..4));
    });
    h.text("海");
    assert_eq!(h.source(), "甲海\nrow two\nend");
    h.key("cmd-z");
    assert_eq!(h.selected(), "🍃e\u{301}");
    h.pass("ime_utf16_selection_geometry_hit_testing_and_reconversion_undo");

    h.key("cmd-a");
    h.text("first row\nsecond row\nlast row");
    h.drag_text(23, 3, 3, false);
    assert_eq!(h.selected(), "first row\nsecond row\nlast row");
    assert!(h.apply(|ed, w, cx| ed.selected_text_range(false, w, cx).unwrap().reversed));
    h.key("left");
    h.drag_text(18, 2, 2, false);
    assert_eq!(h.selected(), "first row\nsecond row");
    h.key("right");
    h.drag_text(12, 7, 1, false);
    assert_eq!(h.selected(), "ow\nse");
    h.text("改");
    assert_eq!(h.source(), "first r改cond row\nlast row");
    h.key("cmd-z");
    assert_eq!(h.selected(), "ow\nse");
    h.pass("reverse_triple_double_and_single_drag_replace_the_selected_text");
}

fn punctuation_and_find(h: &mut Harness) {
    h.act("set:pair:false");
    h.act("smartQuotes");
    h.act("smartDash");
    h.key("cmd-a");
    h.key("backspace");
    for token in [
        "\"", "文字", "\"", " ", "'", "句", "'", "-", "-", ".", ".", ".",
    ] {
        h.text(token);
    }
    assert_eq!(h.source(), "“文字” ‘句’—…");
    h.key("shift-enter");
    h.text("＃＃");
    h.text(" ");
    h.text("标题");
    assert_eq!(h.source(), "“文字” ‘句’—…\n## 标题");
    h.act("relaxed");
    h.key("shift-enter");
    h.text("＃");
    h.text(" ");
    assert!(h.source().ends_with("\n＃ "));
    h.act("relaxed");
    h.act("set:smartMode:Render");
    h.key("cmd-a");
    h.key("backspace");
    for token in ["\"", "x", "\"", "-", "-", ".", ".", "."] {
        h.text(token);
    }
    assert_eq!(h.source(), "\"x\"--...");
    h.act("smartQuotes");
    h.act("smartDash");
    h.act("set:smartMode:Input");
    h.act("set:pair:true");
    h.pass("smart_punctuation_input_vs_display_and_full_width_heading_policy");

    h.key("cmd-a");
    h.text("Cat cat catfish cat");
    h.key("cmd-up");
    h.key("cmd-g");
    h.text("cat");
    assert_eq!(h.selected(), "Cat");
    h.act("find-options");
    h.key("enter");
    assert_eq!(h.selected(), "cat");
    h.act("words");
    h.key("enter");
    h.key("shift-enter");
    h.act("toggle-replace");
    h.key("tab");
    h.text("海\n岸");
    h.key("enter");
    assert_eq!(h.source(), "Cat 海 岸 catfish cat");
    assert_eq!(h.selected(), "cat");
    h.key("shift-tab");
    h.act("regex");
    h.key("cmd-a");
    h.text("(");
    h.act("replace-all");
    assert_eq!(h.source(), "Cat 海 岸 catfish cat");
    h.key("escape");
    h.key("cmd-z");
    assert_eq!(h.source(), "Cat cat catfish cat");
    h.pass("find_options_replace_next_invalid_regex_and_undo");
}

fn table_commands(h: &mut Harness) {
    const TABLE: &str = "| A | B |\n| --- | ---: |\n| x | y |\n| 1 | 2 |";
    h.key("cmd-a");
    h.text(TABLE);
    h.act("goto:27");
    h.key("cmd-e");
    assert_eq!(h.selected(), "x");
    h.key("tab");
    assert_eq!(h.selected(), "y");
    h.key("shift-tab");
    assert_eq!(h.selected(), "x");
    h.key("cmd-l");
    assert_eq!(h.selected(), "| x | y |");
    h.act("goto:27");
    h.act("row-down");
    assert_eq!(
        h.source(),
        "| A | B |\n| --- | ---: |\n| 1 | 2 |\n| x | y |"
    );
    h.act("row-up");
    assert_eq!(h.source(), TABLE);
    h.act("col-right");
    assert_eq!(
        h.source(),
        "| B | A |\n| ---: | --- |\n| y | x |\n| 2 | 1 |"
    );
    h.act("col-left");
    assert_eq!(h.source(), TABLE);
    h.act("col-before");
    assert_eq!(
        h.source(),
        "|  | A | B |\n| --- | --- | ---: |\n|  | x | y |\n|  | 1 | 2 |"
    );
    h.act("col-delete");
    assert_eq!(h.source(), TABLE);
    for action in ["row-before", "above"] {
        h.act(action);
        assert_eq!(
            h.source(),
            "| A | B |\n| --- | ---: |\n|  |  |\n| x | y |\n| 1 | 2 |",
            "{action}"
        );
        h.act("row-delete");
        assert_eq!(h.source(), TABLE);
    }
    h.key("enter");
    assert_eq!(
        h.source(),
        "| A | B |\n| --- | ---: |\n| x | y |\n|  |  |\n| 1 | 2 |"
    );
    h.key("cmd-z");
    h.act("align-left");
    assert!(h.source().contains("| :--- | ---: |"));
    h.act("align-right");
    assert!(h.source().contains("| ---: | ---: |"));
    h.act("column-left:0");
    assert!(h.source().contains("| :--- | ---: |"));
    h.act("pretty");
    assert_eq!(
        h.source(),
        "| A    | B    |\n| :--- | ---: |\n| x    | y    |\n| 1    | 2    |"
    );
    h.act("table-delete");
    assert_eq!(h.source(), "");
    h.key("cmd-z");
    h.key("cmd-z");
    assert_eq!(
        h.source(),
        "| A | B |\n| :--- | ---: |\n| x | y |\n| 1 | 2 |"
    );
    h.pass("table_menu_move_insert_delete_align_and_prettify_keep_data_and_undo");

    h.key("cmd-a");
    h.text(TABLE);
    h.act("goto:27");
    h.text("|");
    assert_eq!(
        h.source(),
        "| A | B |\n| --- | ---: |\n| \\|x | y |\n| 1 | 2 |"
    );
    h.key("cmd-z");
    h.key("cmd-shift-d");
    assert_eq!(h.source(), "| A | B |\n| --- | ---: |\n|  | y |\n| 1 | 2 |");
    h.key("cmd-z");
    h.act("goto:27");
    h.key("cmd-e");
    h.key("tab");
    h.text("y2");
    assert_eq!(
        h.source(),
        "| A | B |\n| --- | ---: |\n| x | y2 |\n| 1 | 2 |"
    );
    h.pass("table_escape_typed_pipe_and_limit_word_deletion_to_cell");
}

fn context_tools(h: &mut Harness) {
    let context = |h: &mut Harness, pos| {
        let caret = h.apply(|ed, _, _| ed.page.caret(pos));
        h.click_button(caret.x + 0.5, caret.y + 40., false, MouseButton::Right);
    };
    h.key("cmd-a");
    h.text("```rust\nfn f() {\nlet s = \"}\";\n}\n```\n\nend");
    h.act("set:codeIndent:2");
    context(h, 11);
    h.key("down");
    h.key("down");
    h.key("enter");
    assert_eq!(
        mac::call("paste", json!({}))["text"],
        "fn f() {\nlet s = \"}\";\n}"
    );
    h.act("indent-code");
    assert_eq!(
        h.source(),
        "```rust\nfn f() {\n  let s = \"}\";\n}\n```\n\nend"
    );
    h.key("cmd-z");
    h.act("goto:20");
    h.key("cmd-l");
    h.act("set:codeAutoTab:true");
    h.key("shift-tab");
    assert_eq!(h.selected(), "  let s = \"}\";");
    h.act("language");
    h.text("pyth");
    h.key("up");
    h.key("down");
    h.key("enter");
    assert!(h.source().starts_with("```python\n"));
    h.act("language");
    h.text("rust");
    h.key("cmd-/");
    assert!(h.source().starts_with("```rust\n"));
    h.key("cmd-/");
    h.act("language");
    h.text("rust");
    h.key("enter");
    h.act("language");
    h.text("bad`fence");
    h.key("enter");
    assert!(h.source().starts_with("```rust\n"));
    h.act("language");
    h.text("python");
    let body = h.apply(|ed, _, _| ed.page.caret(14));
    h.click(body.x + 0.5, body.y + 40., false);
    assert!(h.source().starts_with("```python\n"));
    h.key("cmd-z");
    assert!(h.source().starts_with("```rust\n"));
    h.act("delete-code");
    assert_eq!(h.source(), "\n\nend");
    h.key("cmd-z");
    assert_eq!(
        h.source(),
        "```rust\nfn f() {\n  let s = \"}\";\n}\n```\n\nend"
    );
    h.pass("context_code_copy_reindent_language_handoff_delete_and_undo");

    h.key("cmd-down");
    h.key("cmd-a");
    const CODE: &str = "```rust\nhello\nworld\n```\n\nend";
    h.text(CODE);
    h.act("set:codeAutoTab:false");
    h.act("set:codeIndent:0");
    h.act("goto:8");
    h.key("tab");
    assert_eq!(h.source(), CODE.replace("hello", "\thello"));
    h.key("cmd-z");
    h.act("set:codeIndent:2");
    h.act("goto:8");
    h.key("cmd-a");
    assert_eq!(h.selected(), "hello\nworld");
    h.key("tab");
    assert!(h.source().contains("  hello\n  world"));
    h.key("shift-tab");
    assert_eq!(h.source(), CODE);
    h.act("goto:9");
    let start = h.apply(|ed, _, _| ed.page.caret(9).x);
    h.act("number-code");
    assert_ne!(h.apply(|ed, _, _| ed.page.caret(9).x), start);
    h.act("number-code");
    assert_eq!(h.apply(|ed, _, _| ed.page.caret(9).x), start);
    assert_eq!(h.source(), CODE);
    h.pass("code_tab_indents_selection_and_line_number_toggle_preserves_source");

    h.key("cmd-down");
    h.key("cmd-a");
    h.text("x + y");
    h.key("cmd-a");
    h.key("cmd-alt-b");
    assert_eq!(h.source(), "$$\nx + y\n$$");
    context(h, 4);
    h.key("enter");
    assert_eq!(mac::call("paste", json!({}))["text"], "$$\nx + y\n$$");
    h.act("copy-tex");
    assert_eq!(mac::call("paste", json!({}))["text"], "x + y");
    h.act("math-refresh");
    h.key("cmd-alt-b");
    assert_eq!(h.source(), "x + y");
    h.key("cmd-a");
    h.text("$$x^2$$");
    h.act("goto:3");
    h.key("cmd-alt-b");
    assert_eq!(h.source(), "x^2");
    h.key("cmd-z");
    h.act("delete-math");
    assert_eq!(h.source(), "");
    h.key("cmd-z");
    assert_eq!(h.source(), "$$x^2$$");
    h.pass("context_formula_tex_and_markup_copy_unwrap_and_delete");

    h.key("cmd-a");
    h.text("| A | B |\n| --- | --- |\n| cat | dog |");
    h.act("goto:27");
    context(h, 27);
    h.key("enter");
    assert_eq!(
        h.source(),
        "| A | B |\n| --- | --- |\n| cat | dog |\n|  |  |"
    );
    h.key("cmd-z");
    h.key("cmd-a");
    h.text("这是一个包含很多中文和 Emoji 🍃 的长选区，请保留整个原文。");
    h.key("cmd-a");
    context(h, 6);
    h.key("escape");
    assert_eq!(h.selected(), h.source());
    h.pass("context_table_add_row_and_long_selection_survive_menu_dismissal");
}

fn links_and_read_only(h: &mut Harness) {
    const ADDRESS: &str = "https://example.invalid/a/long/path/that/exceeds/the/width/of/the/preview/and/must/be/copied/in/full";
    h.key("cmd-a");
    h.text(ADDRESS);
    h.key("cmd-a");
    h.key("cmd-k");
    h.text("链接");
    let link = format!("[链接]({ADDRESS})");
    assert_eq!(h.source(), link);
    h.act("goto:1");
    h.key("cmd-ctrl-d");
    h.key("down");
    h.key("enter");
    assert_eq!(mac::call("paste", json!({}))["text"], ADDRESS);
    h.act("edit-link");
    h.text("更改");
    h.key("tab");
    h.text("a b(1).md");
    h.key("shift-tab");
    h.key("enter");
    assert_eq!(h.source(), "[更改](a%20b%281%29.md)");
    h.key("cmd-z");
    assert_eq!(h.source(), link);
    h.act("goto:1");
    h.act("unlink");
    assert_eq!(h.source(), "链接");
    mac::call("copy", json!({"text":"plain text"}));
    h.key("cmd-a");
    h.key("cmd-k");
    h.text("#chapter");
    assert_eq!(h.source(), "[链接](#chapter)");
    h.key("cmd-a");
    h.text("插图");
    h.key("cmd-a");
    h.key("cmd-ctrl-i");
    h.text("cover.png");
    assert_eq!(h.source(), "![插图](cover.png)");
    let image = h.apply(|ed, _, _| ed.page.caret(2));
    h.click_button(image.x + 0.5, image.y + 40., false, MouseButton::Right);
    h.key("escape");
    assert_eq!(h.source(), "![插图](cover.png)");
    h.pass("lookup_copy_complete_address_edit_unlink_and_insert_local_image");

    const DRAFT: &str = "alpha beta\n\n第二段";
    h.key("cmd-a");
    h.text(DRAFT);
    h.key("cmd-up");
    h.key("cmd-d");
    h.key("cmd-ctrl-d");
    assert_eq!(h.selected(), "alpha");
    h.act("readonly");
    for key in [
        "cmd-shift-d",
        "cmd-shift-backspace",
        "cmd-b",
        "cmd-4",
        "ctrl-x",
        "cmd-k",
        "cmd-x",
        "cmd-v",
        "cmd-z",
        "delete",
        "enter",
        "tab",
    ] {
        h.key(key);
        assert_eq!(h.source(), DRAFT, "{key}");
    }
    h.apply(|ed, w, cx| {
        ed.replace_and_mark_text_in_range(None, "ni", Some(2..2), w, cx);
        assert_eq!(ed.marked_text_range(w, cx), None);
    });
    h.text("你");
    assert_eq!(h.source(), DRAFT);
    h.key("cmd-up");
    h.key("cmd-d");
    h.key("cmd-c");
    assert_eq!(mac::call("paste", json!({}))["text"], "alpha");
    h.act("readonly");
    h.text("甲");
    assert_eq!(h.source(), "甲 beta\n\n第二段");
    h.pass("read_only_blocks_shortcuts_and_ime_allows_copy_and_resumes_at_selection");
}

fn window_commands(h: &mut Harness) {
    let writer = h.win;
    let open = |h: &mut Harness, action: &str| {
        let existing = h.cx.update(|cx| cx.windows());
        if action == "preferences" {
            h.key("cmd-,");
        } else {
            h.act(action);
        }
        let opened = h.cx.update(|cx| {
            cx.windows()
                .into_iter()
                .filter(|win| !existing.contains(win))
                .filter_map(|win| win.downcast::<Editor>())
                .collect::<Vec<_>>()
        });
        assert_eq!(opened.len(), 1, "{action}");
        h.win = opened[0];
        h.draw();
    };
    h.key("cmd-a");
    h.text("未保存的 **文稿**");
    h.act("set:locale:English");
    h.act("share");
    h.apply(|ed, _, _| assert_eq!(ed.active_dialog().unwrap().1, "Save before sharing?"));
    h.key("escape");
    open(h, "preferences");
    h.act("reset");
    h.apply(|ed, _, _| assert_eq!(ed.active_dialog().unwrap().1, "Reset Preferences?"));
    h.key("escape");
    h.apply(|ed, w, cx| ed.command("escape", w, cx));
    h.win = writer;
    assert_eq!(h.source(), "未保存的 **文稿**");
    h.pass("cancel_share_and_preferences_reset_leave_unsaved_writer_unchanged");
    open(h, "duplicate");
    assert_eq!(h.source(), "未保存的 **文稿**");
    h.key("cmd-down");
    h.text("副本");
    assert_eq!(h.source(), "未保存的 **文稿**副本");
    h.key("cmd-w");
    h.apply(|ed, w, cx| ed.command("secondary", w, cx));
    h.win = writer;
    assert_eq!(h.source(), "未保存的 **文稿**");
    open(h, "new-window");
    assert_eq!(h.source(), "");
    h.text("另一份");
    h.key("cmd-w");
    h.apply(|ed, w, cx| ed.command("secondary", w, cx));
    h.win = writer;
    assert_eq!(h.source(), "未保存的 **文稿**");
    h.pass("duplicate_draft_and_new_window_have_independent_edit_histories");

    for (language, id, title) in [
        ("English", "guide", "# Write your first paragraph"),
        ("English", "reference", "# Markdown reference"),
        ("English", "shortcuts", "# Shortcut Keys"),
        ("简体中文", "guide", "# 从第一段文字开始"),
        ("简体中文", "reference", "# Markdown 语法参考"),
        ("简体中文", "shortcuts", "# 快捷键"),
    ] {
        h.act(&format!("set:locale:{language}"));
        open(h, id);
        let article = h.source();
        assert!(article.starts_with(title), "{language} {id}");
        if id == "shortcuts" {
            for shortcut in ["⌘/", "⇧⌘/", "⇧⌘H", "⌘1", "⌘0", "⌘B"] {
                assert!(article.contains(shortcut), "missing {shortcut}");
            }
        }
        h.key("cmd-a");
        h.text("覆盖");
        assert_eq!(h.source(), article);
        h.apply(|ed, w, cx| ed.command("close", w, cx));
        h.win = writer;
        assert_eq!(h.source(), "未保存的 **文稿**");
    }
    h.pass("help_menus_open_bilingual_read_only_guides_reference_and_shortcuts");
}
