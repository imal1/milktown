use milktown::{document::*, markdown::*, table::*};

#[path = "editor/document.rs"]
mod document;
#[path = "editor/glyphs.rs"]
mod glyphs;
#[path = "editor/markdown.rs"]
mod markdown;
#[path = "parity/settings_profiles.rs"]
mod settings_profiles;
#[path = "editor/table.rs"]
mod table;

#[test]
fn roundtrip_keeps_unrelated_bytes() {
    let original = "\u{feff}---\r\ntitle: 茶\r\n---\r\n\r\n***Bold***  \r\n\r\n中文 🦀\r\n";
    let mut d = Document::new(original);
    assert_eq!(d.disk_text(), original);
    let p = d.source().find("茶").unwrap();
    d.replace(p..p + 3, "小镇");
    assert!(d.dirty());
    assert_eq!(d.disk_text(), original.replace("茶", "小镇"));
    d.undo(false);
    assert_eq!(d.disk_text(), original);
    assert!(!d.dirty());
    d.undo(true);
    d.did_save();
    assert!(!d.dirty());
    d.undo(false);
    assert!(d.dirty());
}
#[test]
fn composition_is_one_edit() {
    let mut d = Document::new("A🍎B");
    d.select(1..5);
    d.compose(None, "ni", Some(2..2));
    assert_eq!(d.marked, Some(1..3));
    d.compose(None, "你🙂", Some(1..3));
    assert_eq!(d.selected(), "🙂");
    d.input(None, "你好");
    assert_eq!(d.source(), "A你好B");
    d.undo(false);
    assert_eq!(d.source(), "A🍎B");
    assert_eq!(d.selected(), "🍎");
    assert_eq!(d.utf16_range(1..5), 1..3);
    assert_eq!(d.byte_range(1..3), 1..5);
}
#[test]
fn grapheme_and_crlf() {
    let mut d = Document::new("e\u{301}👩‍🎨\r\n");
    d.to(d.len(), false);
    d.erase(false, false, false);
    assert_eq!(d.source(), "e\u{301}👩‍🎨");
    d.erase(false, false, false);
    assert_eq!(d.source(), "e\u{301}");
    d.erase(false, false, false);
    assert_eq!(d.len(), 0);
    d.input(None, "中");
    d.input(None, "文");
    d.undo(false);
    assert_eq!(d.source(), "")
}
#[test]
fn inline_syntax_changes_at_focus() {
    let d =
        Document::new("**加粗**，中英 *italic* [链接](https://example.org) `let` ==亮== :smile:");
    let line = &d.index.lines[0];
    let v = project(line, None, 0..d.len(), Features::default());
    assert_eq!(v.text, "加粗，中英 italic 链接 let 亮 😄");
    let a = project(line, Some(2), 0..d.len(), Features::default());
    assert!(a.text.starts_with("**加粗**，中英"));
    for (p, _) in v.text.char_indices() {
        assert_eq!(v.visible_at(v.source_at(p)), p)
    }
}
#[test]
fn incrementally_matches_full_parse() {
    let mut seed = 54u64;
    let mut rand = |n: usize| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        (seed >> 32) as usize % n
    };
    let mut d =
        Document::new("---\nt: a\n---\nhello\n\n```rs\nlet i = 1;\n```\n\n| a |\n|---|\n| 2 |\n");
    let options = [
        "# 标题", "**hi**", "🌲", "\r\n", "\n", "---", "$$", "```", "a", "", "> ", "|---|",
        "<div>", "</div>", "1. ", "\r",
    ];
    for _ in 0..1800 {
        let r = d.bound(rand(d.len() + 1));
        let to = d.bound((r + rand(9)).min(d.len()));
        d.replace(r..to, options[rand(options.len())]);
        let all = Index::new(&d.source());
        assert_eq!(d.index.lines, all.lines, "{:?}", d.source());
    }
}
#[test]
fn table_editing() {
    let mut d = Document::new("| A | B |\n|---|:---:|\n| one | a\\|b |\nend");
    d.to(2, false);
    assert!(Table::apply(&mut d, TableOp::Right));
    assert_eq!(Table::current(&d).unwrap().rows[1][0], "a\\|b");
    Table::apply(&mut d, TableOp::RowAfter);
    assert_eq!(Table::current(&d).unwrap().rows.len(), 3);
    Table::apply(&mut d, TableOp::ColAfter);
    assert_eq!(Table::current(&d).unwrap().delim.len(), 3);
    Table::apply(&mut d, TableOp::Alignment(Align::Right));
    assert!(d.source().ends_with("\nend"));
    for _ in 0..4 {
        d.undo(false)
    }
    assert_eq!(d.source(), "| A | B |\n|---|:---:|\n| one | a\\|b |\nend");
}
#[test]
fn list_and_quote_continuation() {
    for (s, t) in [
        ("9. nine", "10. "),
        ("- [x] checked", "- [ ] "),
        ("> q", "> "),
    ] {
        let mut d = Document::new(s);
        d.to(d.len(), false);
        d.enter(false, false, true);
        assert_eq!(d.source(), format!("{}\n{}", s, t));
        d.enter(false, false, true);
        assert_eq!(d.source(), format!("{s}\n"));
    }
}
#[test]
fn read_only_keeps_source() {
    let mut d = Document::new("abc");
    d.readonly = true;
    d.to(3, false);
    d.erase(false, false, false);
    d.input(None, "a");
    d.insert("x");
    d.compose(None, "写", None);
    d.surround("*", "*");
    assert_eq!(d.source(), "abc");
    assert!(!d.dirty())
}

#[test]
fn reference_link_tracks_another_paragraph() {
    let mut d = Document::new(
        "[Weather][A B] · [news][] · [Book]\n\n[^note]: a note\n\n[A b]: <./雨 季.md> \"title\"\n[NEWS]: /x\n[Book]: https://book.example.org/",
    );
    let inline = |d: &Document| {
        let l = &d.index.lines[0];
        project(l, None, l.prefix..l.raw.len(), Features::default()).text
    };
    assert_eq!(
        inline(&d),
        "Weather · news · Book",
        "{:?}",
        d.index.lines[0].marks
    );
    assert_eq!(d.index.resolve_ref(" A   b "), Some("./雨 季.md"));
    let p = d.source().find("[A b]:").unwrap();
    d.replace(p..p + 6, "[New]:");
    assert_eq!(inline(&d), "[Weather][A B] · news · Book");
    assert_eq!(d.index.lines, Index::new(&d.source()).lines);
    d.undo(false);
    assert_eq!(inline(&d), "Weather · news · Book");
}
#[test]
fn export_respects_extensions_and_code() {
    use milktown::{export, settings::Prefs};
    let mut p = Prefs::default();
    let s = "# Title\n\n[toc]\n\n水 H~2~O、x^2^、==高亮==、:sparkles:。`x^2^。`\n\nhttps://example.org/a(b).\n\n[https://a.co](https://b.co)\n\nText [^note]\n\n[^note]: footnote";
    let html = export::body(s, &p, None, false);
    for expected in [
        "H<sub>2</sub>O",
        "x<sup>2</sup>",
        "<mark>高亮</mark>",
        "✨",
        "<code>x^2^。</code>",
        "href=\"#title\"",
        "class=\"md-toc-content\"",
        "class=\"md-toc-item md-toc-h1\"",
        "class=\"md-toc-inner\"",
        "class=\"md-heading\"",
        "href=\"https://example.org/a(b)\"",
        "<a href=\"https://b.co\">https://a.co</a>",
        "footnote-definition",
    ] {
        assert!(html.contains(expected), "missing {expected} in {html}");
    }
    p.set("sub", false);
    p.set("sup", false);
    p.set("highlight", false);
    p.set("emoji", false);
    let html = export::body(s, &p, None, false);
    assert!(html.contains("H~2~O、x^2^、==高亮==、:sparkles:"));
}
#[test]
fn untrusted_html_and_link_targets_are_not_executable() {
    use milktown::{export, settings::Prefs};
    let html = export::body(
        "[x](javascript:evil)\n\n<script>boom</script>\n\n<img src='x' onerror='danger'>",
        &Prefs::default(),
        None,
        false,
    );
    assert!(!html.contains("<script") && !html.contains("<img ") && !html.contains("javascript:"));
}

#[test]
fn fences_complete_in_place_without_a_duplicate_closing_marker() {
    for (s, at, expected) in [
        ("```rust\nlater", 7, "```rust\n\n```\nlater"),
        ("~~~~js\r\nlater", 6, "~~~~js\r\n\r\n~~~~\r\nlater"),
        ("$$\nA\n$$", 2, "$$\n\nA\n$$"),
        ("```\n1. list\n```", 11, "```\n1. list\n\n```"),
        ("```\n> not a quote\n```", 17, "```\n> not a quote\n\n```"),
        ("$$\nx", 2, "$$\n\n$$\nx"),
    ] {
        let mut d = Document::new(s);
        d.to(at, false);
        d.enter(false, false, true);
        assert_eq!(d.source(), expected);
        d.undo(false);
        assert_eq!(d.source(), s);
    }
}
#[test]
fn footnotes_keep_selection_and_source_endings() {
    let s = "文字 a[^1]\r\n\r\n[^2]: note\r\n";
    let mut d = Document::new(s);
    d.select(0..6);
    d.footnote();
    assert_eq!(
        d.source(),
        "文字[^3] a[^1]\r\n\r\n[^2]: note\r\n\r\n[^3]: \r\n"
    );
    d.input(None, "引用");
    assert!(d.source().ends_with("[^3]: 引用\r\n"));
    d.undo(false);
    d.undo(false);
    assert_eq!(d.source(), s);
    assert_eq!(d.selected(), "文字");
}
#[test]
fn multi_line_block_extents() {
    let mut d = Document::new("Title\n===\n\nfirst\nsecond\nthird\n\nlast");
    assert_eq!(d.slice(d.paragraph()), "Title\n===");
    d.to(18, false);
    assert_eq!(d.slice(d.paragraph()), "first\nsecond\nthird");
}
#[test]
fn explicit_break_is_mapped_to_the_whole_tag() {
    let d = Document::new("A<br/>B");
    let p = project(&d.index.lines[0], None, 0..d.len(), Features::default());
    assert_eq!(p.text, "A\u{200b}B");
    assert_eq!(p.source_at(1), 1);
    assert_eq!(p.source_at(4), 6);
    assert_eq!(p.spans[1].flags, BREAK);
}

#[test]
fn full_width_markup_preserves_source_and_positions() {
    let input = "＃ 标题\r\n\r\n先【小镇】（https://example.com）后\r\n\r\n！【照片】（岸.png）\r\n\r\n- 【x】 勾选\r\n\r\n〉 引用\r\n\r\n【说明】【ref】\r\n\r\n【ref】： https://abc.local\r\n";
    let mut d = Document::new(input);
    assert_eq!(d.index.outline()[0].2, "标题");
    let lines = &d.index.lines;
    assert_eq!(lines[4].kind, Kind::Image("岸.png".into()));
    assert_eq!(lines[6].content(), "勾选");
    assert_eq!(lines[8].kind, Kind::Quote);
    for (i, label, url) in [
        (2, "小镇", "https://example.com"),
        (4, "照片", "岸.png"),
        (10, "说明", "https://abc.local"),
    ] {
        let l = &lines[i];
        let mark = l.marks.iter().find(|x| x.flags & LINK != 0).unwrap();
        assert_eq!(&l.raw[mark.inner.clone()], label);
        assert_eq!(mark.value, url);
        let visual = project(l, None, 0..l.raw.len(), Features::default());
        let x = visual.text.find(label).unwrap();
        assert_eq!(visual.source_at(x), l.raw.find(label).unwrap());
    }
    let task = &lines[6];
    let x = task.start + list_prefix(&task.raw).unwrap().task.unwrap();
    d.replace(x..x + 1, " ");
    assert_eq!(d.disk_text(), input.replace("【x】", "【 】"));
    d.undo(false);
    assert_eq!(d.disk_text(), input);
    assert!(!d.dirty());
    d.strict_markdown(true);
    assert_eq!(d.index.lines[4].kind, Kind::Plain);
    assert!(d.index.outline().is_empty());
    d.strict_markdown(false);
    assert_eq!(d.disk_text(), input);
    let mut p = milktown::settings::Prefs::default();
    let html = milktown::export::body(input, &p, None, false);
    assert!(
        html.contains("href=\"https://example.com\"")
            && html.contains("checkbox")
            && html.contains("<blockquote>")
    );
    p.set("strict", true);
    let html = milktown::export::body(input, &p, None, false);
    assert!(html.contains("【小镇】") && !html.contains("checkbox"));
}
#[test]
fn punctuation_does_not_rewrite_prose_or_literals() {
    let s = "普通的【括号】（注释）、《书名》和「引号」\n\n`【one】（two）`\n\n```md\n【a】（b）\n```\n";
    let mapped = punctuation::document(s, false);
    assert!(mapped.contains("《书名》和「引号」"));
    assert!(mapped.contains("`【one】（two）`"));
    assert!(mapped.contains("\n【a】（b）\n"));
    assert_eq!(attr("<img src=「一 二.png」>", "src"), Some("一 二.png"));
    assert_eq!(
        punctuation::map("【普通】和（补充）", false).text,
        "【普通】和（补充）"
    );
    assert_eq!(
        punctuation::map("【图】（https://a.co/x(y)）", false).text,
        "[图](https://a.co/x(y))"
    );
}

#[test]
fn smart_rendering_never_rewrites_markdown() {
    let s = "\"Hello\" -- don't... `'--'`";
    let doc = Document::new(s);
    let row = &doc.index.lines[0];
    let mut p = milktown::settings::Prefs::default();
    p.set("smartQuotes", true);
    p.set("smartDash", true);
    assert_eq!(
        project(row, None, 0..s.len(), p.features()).text,
        s.replace('`', "")
    );
    p.set("smartMode", "Render");
    let view = project(row, None, 0..s.len(), p.features());
    assert_eq!(view.text, "“Hello” – don’t… '--'");
    let html = milktown::export::body(s, &p, None, false);
    assert!(
        html.contains("“Hello” – don’t…") && html.contains("<code>'--'</code>"),
        "{html}"
    );
    assert_eq!(doc.source(), s);
    assert!(!doc.dirty());
}

#[test]
fn multiline_style_keeps_absolute_ranges_and_soft_breaks() {
    let s = "前文\n\nalpha **bold\r\n第二行** and e\u{301}  \nend";
    let mut d = Document::new(s);
    let first = s.find("**").unwrap();
    let last = s.rfind("**").unwrap() + 2;
    d.to(s.find('行').unwrap(), false);
    assert_eq!(d.style_range(), Some(first..last));
    let ls = &d.index.lines[2..];
    let clean = joined(ls, None, Features::default());
    assert_eq!(clean.text, "alpha bold 第二行 and e\u{301}  \u{200b}end");
    assert_eq!(
        clean.source_at(clean.text.find('第').unwrap()),
        s.find('第').unwrap() - ls[0].start
    );
    let view = joined(ls, Some(d.cursor()), Features::default());
    assert!(view.text.starts_with("alpha **bold 第二行**"));
    d.replace(0..0, "preface\n");
    d.to(d.source().find('行').unwrap(), false);
    assert_eq!(d.slice(d.style_range().unwrap()), "**bold\r\n第二行**");
    let p = d.source().find("第二行").unwrap();
    d.replace(p..p, "\n");
    assert_eq!(d.index.lines, Index::new(&d.source()).lines);
    assert!(d.style_range().is_none());
}
#[test]
fn hr_and_yaml_tolerate_missing_end() {
    let mut d = Document::new("---\nkey: value\n\n# 已有标题");
    assert_eq!(d.index.lines[0].kind, Kind::Rule);
    assert_eq!(d.index.outline().len(), 1);
    d.insert("");
    let p = d.source().find("\n\n").unwrap() + 1;
    d.replace(p..p, "---\n");
    assert_eq!(d.index.lines[0].kind, Kind::Meta);
    d.replace(p..p + 4, "");
    assert_eq!(d.index.lines[0].kind, Kind::Rule);
    assert_eq!(d.index.lines, Index::new(&d.source()).lines);
    let mut d = Document::new("- 【X】 done");
    d.strict_markdown(true);
    assert!(d.index.lines[0].list().unwrap().task.is_none());
    d.to(d.len(), false);
    d.enter(false, false, true);
    assert!(d.source().ends_with("\n- "));
}
#[test]
fn replacement_boundaries_and_bare_urls() {
    let d = Document::new("hello... See: https://example.org/a--b followed---by :cat:");
    let l = &d.index.lines[0];
    let view = project(
        l,
        None,
        0..l.raw.len(),
        Features {
            quotes: true,
            dashes: true,
            ..Features::default()
        },
    );
    assert_eq!(
        view.text,
        "hello… See: https://example.org/a--b followed—by 🐱"
    );
    for (p, _) in l.raw.char_indices() {
        assert!(view.text.is_char_boundary(view.visible_at(p)))
    }
}

#[test]
fn anchors_html_links_and_email() {
    let content = "# One ###\n\n## One\n\n# One-1\n\n# One\n\n<a id=\"页内\"></a> First\n\n<a href='#one-1' title='this' onclick='bad()'>second</a> and user+foo@site.example";
    let index = Index::new(content);
    for (fragment, pos) in [
        ("one", 0),
        ("one-1", content.find("## One").unwrap()),
        ("one-1-1", content.find("# One-1").unwrap()),
        ("one-2", content.rfind("# One").unwrap()),
        ("%E9%A1%B5%E5%86%85", content.find("<a id").unwrap()),
    ] {
        assert_eq!(index.anchor(fragment), Some(pos), "{fragment}");
    }
    let last = index.lines.last().unwrap();
    let view = project(last, None, 0..last.raw.len(), Features::default());
    assert_eq!(view.text, "second and user+foo@site.example");
    assert_eq!(last.marks.iter().filter(|m| m.flags & LINK != 0).count(), 2);
    let raw = milktown::export::body(content, &Default::default(), None, false);
    assert!(
        raw.contains("<a href=\"#one-1\" title=\"this\">second</a>"),
        "{raw}"
    );
    assert!(!raw.contains("onclick"));
    assert!(raw.contains("href=\"mailto:user+foo@site.example\""));
    assert!(raw.contains("id=\"one-2\""));
}

#[test]
fn numbered_equations_use_document_order_and_forward_refs() {
    use milktown::{export, markdown::math::Equations, settings::Prefs};
    let raw = include_str!("../fixtures/math.md");
    let index = Index::new(raw);
    let n = index.line_at(raw.find("$$").unwrap());
    let eq = Equations::collect(&index, "All", false);
    assert_eq!(
        eq.resolve(r"\eqref{energy} \ref{square} \ref{custom} \ref{unknown}"),
        r"(1) 2 A \ref{unknown}"
    );
    assert!(eq.block(n, "").contains(r"\tag{1}"));
    let eq = Equations::collect(&index, "AMS", false);
    assert_eq!(
        eq.resolve(r"\eqref{energy}; \ref{square}; \eqref{custom}"),
        r"\eqref{energy}; 1; (A)"
    );
    let mut p = Prefs::default();
    p.set("mathNumber", "All");
    let html = export::body(raw, &p, None, false);
    for label in ["1", "2", "3", "A", "4"] {
        assert!(html.contains(&format!("\\tag{{{label}}}")), "{html}")
    }
    assert!(!html.contains(r"\label"));
    assert!(html.contains(">(1)</span>"), "{html}");
    p.set("mathLines", true);
    let html = export::body(r"$$a\\b$$", &p, None, false);
    assert!(html.contains(r"\displaylines{a\\b}"));
}
#[test]
fn legacy_math_and_currency() {
    use milktown::{export, settings::Prefs};
    for (s, normal, legacy) in [
        ("a $ E = 2 $ b", false, true),
        ("x $y$9", false, true),
        ("code `$ a $`", false, false),
        ("normal $x^2$", true, true),
    ] {
        let d = Document::new(s);
        for (compat, expected) in [(false, normal), (true, legacy)] {
            let mut p = Prefs::default();
            p.set("legacyMath", compat);
            let view = project(&d.index.lines[0], None, 0..s.len(), p.features());
            assert_eq!(
                view.spans.iter().any(|s| s.flags & MATH != 0),
                expected,
                "{s} {compat}"
            );
            let html = export::body(s, &p, None, false);
            assert_eq!(html.contains("math-inline"), expected, "{html} {compat}");
        }
    }
    let mut p = Prefs::default();
    p.set("math", false);
    assert!(export::body("$$e^x$$", &p, None, false).contains("math-display"));
}

#[test]
fn structural_table_edits_preserve_existing_lexemes() {
    let source = "前言\r\n\r\n  | 標題   |X|  \r\n| :--------   |---: |\r\n|  a\\|b| `c|d`   |\n| last   |end|\r\n\r\nrest";
    let mut doc = Document::new(source);
    doc.to(source.find("a\\|b").unwrap() + 1, false);
    Table::apply(&mut doc, TableOp::Alignment(Align::Center));
    assert_eq!(doc.source(), source.replace(":--------", ":---:"));
    Table::apply(&mut doc, TableOp::RowAfter);
    let with_blank = doc.source();
    assert!(with_blank.contains("|  a\\|b| `c|d`   |\n|  |  |\r\n| last   |end|\r\n"));
    Table::apply(&mut doc, TableOp::DeleteRow);
    assert_eq!(doc.source(), source.replace(":--------", ":---:"));
    assert!(Table::reorder(&mut doc, true, 0, 1));
    assert!(doc.source().contains("| `c|d`   |  a\\|b|\n"));
    for _ in 0..4 {
        doc.undo(false)
    }
    assert_eq!(doc.source(), source);
}

#[test]
fn spreadsheet_paste_expands_table_without_destroying_neighbors() {
    let source = "First | Second\r\n--- | ---\r\nA | B\r\n\r\nUnchanged";
    let mut doc = Document::new(source);
    doc.to(source.find(" B").unwrap() + 1, false);
    assert!(Table::paste(
        &mut doc,
        "01\t\"two\nlines\"\r\n03\t\"A\"\"B|C\"\r\n"
    ));
    let table = Table::current(&doc).unwrap();
    assert_eq!(table.rows[1], ["A", "01", "two<br>lines"]);
    assert_eq!(table.rows[2], ["", "03", "A\"B\\|C"]);
    assert_eq!((table.at, table.delim.len()), ((2, 2), 3));
    assert!(doc.source().ends_with("\r\n\r\nUnchanged"));
    doc.undo(false);
    assert_eq!(doc.source(), source);
}

#[test]
fn alert_continuations_and_unknown_markers_are_lossless() {
    let raw = "> [!WARNING]\n> handle carefully\n>\n> Last\n\n> [!new] Do not hide this\n";
    let mut d = Document::new(raw);
    for l in &d.index.lines[..4] {
        assert_eq!(l.kind, Kind::Alert("WARNING".into()))
    }
    assert_eq!(d.index.lines[5].kind, Kind::Quote);
    d.replace(4..11, "NOTE");
    for l in &d.index.lines[..4] {
        assert_eq!(l.kind, Kind::Alert("NOTE".into()))
    }
    d.undo(false);
    assert_eq!(d.source(), raw);
    let html = milktown::export::body(raw, &Default::default(), None, false);
    assert!(
        html.contains("markdown-alert-warning")
            && html.contains(">Warning</p>")
            && html.contains("Do not hide this"),
        "{html}"
    );
}

#[test]
fn list_numbers_and_quoted_tasks_preserve_the_marker_source() {
    let raw = "3. first\n   1. inner\n   1. second\n1. more";
    let mut d = Document::new(raw);
    let mut numbering = lists::Sequences::default();
    let viewed = d
        .index
        .lines
        .iter()
        .map(|l| {
            let m = numbering.advance(l);
            (m.level, m.number)
        })
        .collect::<Vec<_>>();
    assert_eq!(viewed, [(0, 3), (1, 1), (1, 2), (0, 4)]);
    assert_eq!(lists::label("lower-roman", 14), "xiv.");
    assert_eq!(lists::label("upper-latin", 28), "AB.");
    d.to(d.len(), false);
    d.enter(false, false, true);
    assert_eq!(d.source(), format!("{raw}\n5. "));
    d.undo(false);
    assert_eq!(d.source(), raw);
    let mut d = Document::new("> - [x] done");
    let p = d.index.lines[0].list().unwrap();
    assert_eq!(p.task, Some(5));
    d.to(d.len(), false);
    d.enter(false, false, true);
    assert_eq!(d.source(), "> - [x] done\n> - [ ] ");
    d.enter(false, false, true);
    assert_eq!(d.source(), "> - [x] done\n> ");
    d.enter(false, false, true);
    assert_eq!(d.source(), "> - [x] done\n");
}

#[test]
fn undo_keeps_eol_preference_and_reverse_selection() {
    let mut d = Document::new("甲\n乙\n尾");
    d.select(Selection {
        anchor: d.len(),
        head: 4,
    });
    d.change_eol(true);
    assert_eq!(d.selected(), "乙\r\n尾");
    assert_eq!(d.cursor(), 5);
    d.undo(false);
    assert_eq!(d.eol, "\n");
    assert_eq!(d.cursor(), 4);
    d.undo(true);
    assert_eq!(d.eol, "\r\n");
    d.select(0..d.len());
    d.insert("one\ntwo");
    d.insert("!");
    d.undo(false);
    assert_eq!(d.eol, "\r\n");
    d.enter(true, false, true);
    assert_eq!(d.source(), "one\ntwo\r\n");
}

#[test]
fn moving_and_copying_text_preserves_bytes_and_history() {
    let mut doc = Document::new("甲\n乙👩‍👩‍👧\r\n丙");
    let initial = doc.source();
    let b = initial.find('乙').unwrap();
    let end = initial.find('\r').unwrap();
    doc.select(b..end);
    assert!(!doc.drop_selection(b, false));
    assert!(doc.drop_selection(doc.len(), false));
    assert_eq!(doc.source(), "甲\n\r\n丙乙👩‍👩‍👧");
    assert!(doc.drop_selection(0, true));
    assert_eq!(doc.source(), "乙👩‍👩‍👧甲\n\r\n丙乙👩‍👩‍👧");
    doc.undo(false);
    doc.undo(false);
    assert_eq!(doc.source(), initial);
    assert_eq!(doc.selected(), "乙👩‍👩‍👧");
    assert!(doc.drop_selection(0, false));
    assert_eq!(doc.source(), "乙👩‍👩‍👧甲\n\r\n丙");
    doc.readonly = true;
    assert!(!doc.drop_selection(doc.len(), false));
}

#[test]
fn strong_and_emphasis_do_not_consume_each_others_delimiters() {
    let mut d = Document::new("花与🍃");
    d.select(Selection {
        anchor: d.len(),
        head: 0,
    });
    d.toggle_inline(BOLD, "**", "**");
    d.toggle_inline(ITALIC, "*", "*");
    assert_eq!(d.source(), "***花与🍃***");
    assert_eq!(d.selected(), "花与🍃");
    assert!(d.sel.head < d.sel.anchor);
    d.toggle_inline(BOLD, "**", "**");
    assert_eq!(d.source(), "*花与🍃*");
    d.toggle_inline(ITALIC, "*", "*");
    assert_eq!(d.source(), "花与🍃");
    d.undo(false);
    assert_eq!(d.source(), "*花与🍃*");
    let mut d = Document::new("**甲 乙 丙**");
    d.select(6..9);
    d.toggle_inline(BOLD, "**", "**");
    assert_eq!(d.source(), "**甲** 乙 **丙**");
    assert_eq!(d.selected(), "乙");
}

#[test]
fn multi_block_style_toggles_keep_list_table_and_mixed_eol() {
    let src = "# 题目\r\n\r\n段落一  \n\n- [ ] 任务\r\n> 引言\n\n|甲 | 乙|\n|---|:---:|\n| A   |B |\n\n```md\n*keep*\n```\n";
    let expected = "# **题目**\r\n\r\n**段落一**  \n\n- [ ] **任务**\r\n> **引言**\n\n|**甲** | **乙**|\n|---|:---:|\n| **A**   |**B** |\n\n```md\n*keep*\n```\n";
    let mut d = Document::new(src);
    d.select(0..d.len());
    d.toggle_inline(BOLD, "**", "**");
    assert_eq!(d.source(), expected);
    d.toggle_inline(BOLD, "**", "**");
    assert_eq!(d.source(), src);
    d.undo(false);
    assert_eq!(d.source(), expected);
    d.undo(false);
    assert_eq!(d.source(), src);
    assert_eq!(d.selected(), src);
}

#[test]
fn code_span_longer_than_inner_ticks_and_comment_padding() {
    for (s, expected) in [
        ("a ` b", "``a ` b``"),
        ("x `` y", "```x `` y```"),
        ("`x", "`` `x ``"),
    ] {
        let mut d = Document::new(&format!("text {s}"));
        d.select(5..d.len());
        d.toggle_inline(INLINE_CODE, "`", "`");
        assert_eq!(d.source(), format!("text {expected}"));
        assert_eq!(d.selected(), s);
        d.toggle_inline(INLINE_CODE, "`", "`");
        assert_eq!(d.source(), format!("text {s}"));
    }
    let mut d = Document::new("A small note.");
    d.select(2..7);
    d.toggle_inline(COMMENT, "<!-- ", " -->");
    assert_eq!(d.source(), "A <!-- small --> note.");
    d.toggle_inline(COMMENT, "<!-- ", " -->");
    assert_eq!(d.source(), "A small note.");
}

#[test]
fn unfinished_unicode_markdown_never_creates_invalid_offsets() {
    // Editing frequently leaves dangling markup. Also exercise continuations
    // where a surrounding style opens before or closes after the current row.
    let pieces = [
        "👩🏽‍💻",
        "。",
        "猫",
        "\u{301}",
        "ё",
        "a",
        "1",
        "\r\n",
        "\n",
        "\r",
        "\\",
        " ",
        "（",
        "）",
        "【",
        "】",
        "。",
        "＃ ",
        "＋ ",
        "＊＊",
        "￥",
        "．",
        "＠",
        "：",
        "｜",
        "==",
        "**",
        "*",
        "_",
        "~~",
        "~",
        "^",
        "`",
        "``",
        "```",
        "$",
        "$$",
        "-",
        "\t",
        "<u>",
        "</u>",
        "<a href=\"x\">",
        "</a>",
        "<br>",
        "<!",
        "<!-- ",
        " -->",
        "[^",
        "]",
        "> ",
        "---",
        "[a]",
        "[a]: https://x\n",
        "![",
        "](",
        ")",
        "(",
        ":sunny:",
        "&gt;",
        "\n|a|b|\n|---|---|\n",
        "\n\n",
        "<img src=\"a\">",
        "”",
        "\u{200d}",
        "---\n",
        r"\(",
        r"\)",
        r"\( a_2 \)",
        "\n\\[\n",
        "\n\\]\n",
        "\n> [!NOTE]\n",
        "mail@test.dev",
        "https://a.b",
    ];
    let mut seed = 18899u64;
    let mut pick = |n: usize| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        (seed >> 32) as usize % n
    };
    let count = std::env::var("MILKTOWN_STRESS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(450);
    for round in 0..count {
        let s: String = (0..8 + pick(50))
            .map(|_| pieces[pick(pieces.len())])
            .collect();
        let mut doc = Document::new(&s);
        let strict = round % 3 == 0;
        let mut prefs = milktown::settings::Prefs::default();
        prefs.set("strict", strict);
        prefs.set("remap", round % 5 != 1);
        prefs.set("latexDelimiters", round % 3 != 1);
        prefs.set("alerts", round % 4 != 2);
        prefs.set("autoLinks", round % 7 != 3);
        doc.apply_markdown(&prefs);
        for _ in 0..4 {
            let source = doc.source();
            let position = doc.bound(pick(source.len() + 1));
            for row in &doc.index.lines {
                assert_eq!(row.raw, source[row.start..row.end()]);
                assert!(row.raw.is_char_boundary(row.prefix));
                for m in &row.marks {
                    let (outer, inner) = m.ranges(row);
                    assert!(
                        source.get(outer.clone()).is_some() && source.get(inner.clone()).is_some(),
                        "{source:?} {m:?}"
                    );
                    assert!(outer.start <= inner.start && inner.end <= outer.end);
                }
                let v = project_at(
                    row,
                    (round % 2 == 0).then_some(position),
                    row.prefix..row.raw.len(),
                    Features {
                        quotes: true,
                        dashes: true,
                        legacy_math: true,
                        ..Features::default()
                    },
                );
                for (i, _) in v.text.char_indices() {
                    assert!(
                        row.raw.is_char_boundary(v.source_at(i)),
                        "{v:?} {i} {source:?}"
                    );
                }
                for (i, _) in row.raw.char_indices() {
                    assert!(
                        v.text.is_char_boundary(v.visible_at(i)),
                        "{v:?} {i} {source:?}"
                    );
                }
            }
            let end = doc.bound(position + pick(12));
            doc.replace(position..end, pieces[pick(pieces.len())]);
            let expected = Index::with_extensions(
                &doc.source(),
                strict,
                prefs.on("remap"),
                prefs.extensions(),
            );
            assert_eq!(
                doc.index.lines,
                expected.lines,
                "{source:?} -> {:?}",
                doc.source()
            );
        }
    }
}

#[test]
fn multiline_image_placeholder_is_indivisible() {
    let d = Document::new("a <img src=\"\r\na\"> text");
    let text = joined(&d.index.lines, None, Features::default());
    assert_eq!(text.text.matches('\u{fffc}').count(), 1);
    for (offset, _) in d.source().char_indices() {
        assert!(text.text.is_char_boundary(text.visible_at(offset)));
    }
}

#[test]
fn math_preamble_is_in_document_order_and_leaves_no_global_state() {
    let source = r#"$$a$$

$$
% Define a local symbol
\newcommand{\field}[2][X]{\mathbb{#1}_{#2}}
\def\set#1{\left\{#1\right\}}
$$

$\field{a}$

$$
\set{\field[Y]{b}}\label{second}
$$

```tex
\def\wrong{leak}
```

$$\eqref{second}$$"#;
    let doc = Document::new(source);
    let eqs = math::Equations::collect(&doc.index, "All", false);
    assert!(!eqs.block(0, "").contains("newcommand"));
    assert!(!eqs.block(2, "").contains(r"\tag"));
    let inline = eqs.inline(8, r"\field{a}");
    assert!(inline.contains(r"\newcommand{\field}"));
    assert!(inline.contains(r"\def\set#1"));
    assert!(eqs.block(10, "").contains(r"\tag{2}"));
    let last = eqs.block(doc.lines() - 1, "");
    assert!(last.contains("(2)") && !last.contains("wrong"));
    let other = math::Equations::collect(&Index::new(r"$$\field{a}$$"), "None", false);
    assert_eq!(other.block(0, ""), r"\field{a}");
    assert_eq!(doc.source(), source);
}

#[test]
fn code_and_escaped_pipes_do_not_lose_cells_during_editing() {
    for (text, expected) in [
        ("| a | ``one|`two`` | c |", vec!["a", "``one|`two``", "c"]),
        ("| a | `unfinished | c |", vec!["a", "`unfinished", "c"]),
        (r"| a | b\|c | d |", vec!["a", r"b\|c", "d"]),
        (r" a | b\\|c | d ", vec!["a", r"b\\", "c", "d"]),
        ("| a | `x|y` | `z|q` |", vec!["a", "`x|y`", "`z|q`"]),
    ] {
        let actual: Vec<_> = cells(text).into_iter().map(|range| &text[range]).collect();
        assert_eq!(actual, expected);
    }
    for raw in ["# Title | Q\n---|---", "a|b\n---|---", "[A]: b | B\n-|-"] {
        let index = Index::new(raw);
        assert_eq!(index.lines[0].kind, Kind::Table);
        assert_eq!(index.lines[1].kind, Kind::Delimiter);
    }
    for raw in [
        "a|b\n---|---|---",
        "a|b\n-::|-",
        "`a|b`\n|---|",
        r"a\|b
|---|",
    ] {
        assert!(!Index::new(raw).lines[0].kind.table(), "{raw}");
    }
    let raw = "| a | b |\r\n| - | - |\r\n| -- | -- |\r\n| **open | close** |";
    let mut d = Document::new(raw);
    d.to(2, false);
    let t = Table::current(&d).unwrap();
    assert_eq!(t.rows.len(), 3);
    assert_eq!(t.rows[1], ["--", "--"]);
    assert!(
        !d.index.lines[3]
            .marks
            .iter()
            .any(|mark| mark.flags & BOLD != 0)
    );
    Table::apply(&mut d, TableOp::ColAfter);
    assert!(d.source().contains("| -- |  | -- |"));
    d.undo(false);
    assert_eq!(d.source(), raw);
}

#[test]
fn short_table_rows_are_lazy_and_ime_is_a_single_transaction() {
    for row in ["| A |", "| A", "| A |  ", "a|b"] {
        let raw = format!("| a | b | c |\r\n| - | - | - |\r\n{row}\r\n\r\nend");
        let mut doc = Document::new(&raw);
        Table::jump(&mut doc, 0, 1, 2, true);
        assert_eq!(Table::current(&doc).unwrap().at, (1, 2));
        assert!(!doc.dirty());
        doc.compose(None, "mu", Some(2..2));
        assert_eq!(doc.slice(doc.marked.clone().unwrap()), "mu");
        doc.compose(None, "mutian", Some(6..6));
        doc.input(None, "暮天");
        let table = Table::current(&doc).unwrap();
        assert_eq!(table.rows[1][2], "暮天");
        assert_eq!(table.at, (1, 2));
        doc.undo(false);
        assert_eq!(doc.source(), raw);
        assert!(!doc.dirty());
        doc.undo(true);
        assert!(doc.source().ends_with("暮天 |\r\n\r\nend"));
    }
}

#[test]
fn heading_operations_follow_source_style_and_preserve_selection() {
    let text = "  ＃ 标题\t\n\nOne\r\n  ===  \r\n\n  ##\tHello  ##  \n\nend";
    let mut doc = Document::new(text);
    let end = text.find("Hello").unwrap() + 5;
    let first = text.find("标题").unwrap();
    doc.select(Selection {
        anchor: end,
        head: first,
    });
    doc.heading(|_| 2);
    assert_eq!(
        doc.source(),
        "  ＃＃ 标题\t\n\nOne\r\n  ---  \r\n\n  ##\tHello  ##  \n\nend"
    );
    assert_eq!(doc.selected(), "标题\t\n\nOne\r\n  ---  \r\n\n  ##\tHello");
    assert!(doc.sel.head < doc.sel.anchor);
    doc.heading(|_| 0);
    assert_eq!(doc.source(), "  标题\t\n\nOne\r\n\n  Hello  \n\nend");
    doc.undo(false);
    doc.undo(false);
    assert_eq!(doc.source(), text);
    assert_eq!(
        doc.sel,
        Selection {
            anchor: end,
            head: first
        }
    );
    doc.to(text.find("One").unwrap() + 1, false);
    doc.heading(|_| 4);
    assert!(doc.source().contains("#### One\r\n\n  ##"));
    assert_eq!(doc.cursor(), text.find("One").unwrap() + 6);
    doc.undo(false);
    doc.to(text.find("===").unwrap(), false);
    doc.heading(|_| 0);
    assert!(doc.source().contains("One\r\n\n  ##"));
    doc.undo(false);
    doc.to(text.find("One").unwrap(), false);
    assert!(doc.remove_prefix());
    assert!(doc.source().contains("One\r\n\n  ##"));
}

#[test]
fn enter_in_setext_keeps_rule_attached_to_the_heading() {
    for (pos, result) in [
        (0, "\r\nAB\r\n---\r\nend"),
        (1, "A\r\n---\r\n\r\nB\r\nend"),
        (2, "AB\r\n---\r\n\r\n\r\nend"),
    ] {
        let mut d = Document::new("AB\r\n---\r\nend");
        d.to(pos, false);
        d.enter(false, false, true);
        assert_eq!(d.source(), result);
        assert_eq!(d.index.lines[usize::from(pos == 0)].kind, Kind::Heading(2));
        d.undo(false);
        assert_eq!(d.source(), "AB\r\n---\r\nend");
    }
}

#[test]
fn lists_keep_quoted_tasks_mixed_newlines_and_selection_direction() {
    let original = "引言\n\n＞ - [X] 计划 A\r\n＞   + [ ] 子任务\n＞ 记录 B\r\n\n后记";
    let mut d = Document::new(original);
    let start = original.find("计划").unwrap();
    let end = original.find(" B").unwrap() + 2;
    let sel = Selection {
        anchor: end,
        head: start,
    };
    d.select(sel);
    d.list_style(ListStyle::Ordered, "-");
    assert_eq!(
        d.source(),
        "引言\n\n＞ 1. [X] 计划 A\r\n＞   1. [ ] 子任务\n＞ 2. 记录 B\r\n\n后记"
    );
    assert_eq!(d.selected(), "计划 A\r\n＞   1. [ ] 子任务\n＞ 2. 记录 B");
    assert!(d.sel.head < d.sel.anchor);
    d.undo(false);
    assert_eq!(d.sel, sel);
    assert_eq!(d.source(), original);
    d.list_style(ListStyle::Task, "*");
    assert_eq!(d.source(), original.replace("记录 B", "* [ ] 记录 B"));
    d.task_status(Some(true));
    assert_eq!(
        d.source(),
        original
            .replace("[ ]", "[x]")
            .replace("记录 B", "* [x] 记录 B")
    );
    assert!(d.sel.head < d.sel.anchor);
    d.task_status(None);
    assert_eq!(
        d.source(),
        original
            .replace("[X]", "[ ]")
            .replace("记录 B", "* [ ] 记录 B")
    );
    d.indent(false, 2);
    assert!(
        d.source()
            .contains("＞   - [ ] 计划 A\r\n＞     + [ ] 子任务")
    );
    d.indent(true, 2);
    d.list_style(ListStyle::Quote, "-");
    assert_eq!(
        d.source(),
        "引言\n\n- [ ] 计划 A\r\n  + [ ] 子任务\n* [ ] 记录 B\r\n\n后记"
    );
    assert!(d.sel.head < d.sel.anchor);
}

#[test]
fn block_shortcuts_skip_code_and_do_not_remove_unrelated_syntax() {
    let text = "> > nested\nalso\n\n```text\r\n- [ ] not a task\n```\n\n- [ ] real";
    let mut d = Document::new(text);
    d.select(0..d.len());
    d.task_status(Some(true));
    let with_check = text.replace("[ ] real", "[x] real");
    assert_eq!(d.source(), with_check);
    d.list_style(ListStyle::Quote, "-");
    assert_eq!(
        d.source(),
        with_check
            .replace("\nalso", "\n> also")
            .replace("\n- [x]", "\n> - [x]")
    );
    d.list_style(ListStyle::Quote, "-");
    assert_eq!(d.source(), with_check.replacen("> ", "", 1));
    d.to(0, false);
    d.list_style(ListStyle::Quote, "-");
    assert!(d.source().starts_with("nested"));
}

#[test]
fn paragraph_shortcuts_do_not_join_surrounding_blocks() {
    let mut d = Document::new("a\r\nb\r\n\r\nc");
    d.to(1, false);
    d.insert_paragraph(false, false);
    d.insert("段");
    assert_eq!(d.source(), "a\r\nb\r\n\r\n段\r\n\r\nc");
    d.to(1, false);
    d.insert_paragraph(true, false);
    d.insert("前");
    assert_eq!(d.source(), "前\r\n\r\na\r\nb\r\n\r\n段\r\n\r\nc");
    let mut d = Document::new("```js\ncall()\n```\n下一段");
    d.to(9, false);
    d.insert_paragraph(false, false);
    d.insert("text");
    assert_eq!(d.source(), "```js\ncall()\n```\n\ntext\n\n下一段");
    d.to(8, false);
    d.insert_paragraph(false, true);
    d.insert("more()");
    assert_eq!(d.source(), "```js\ncall()\nmore()\n```\n\ntext\n\n下一段");
}

#[test]
fn a_single_setext_underline_is_valid_but_empty_lines_are_not() {
    let mut d = Document::new("一\r\n=\n\n二\n-\r\n\n正文\n");
    assert_eq!(d.index.lines[0].kind, Kind::Heading(1));
    assert_eq!(d.index.lines[3].kind, Kind::Heading(2));
    assert_eq!(d.index.lines[6].kind, Kind::Plain);
    d.heading(|_| 2);
    assert!(d.source().starts_with("一\r\n-\n\n"));
    d.undo(false);
    d.heading(|_| 0);
    assert!(d.source().starts_with("一\n\n"));
}

#[test]
fn clear_selected_styles_is_delimiter_only_and_one_undo() {
    let original = "## 开头 **first 中间 last**\n\n- [x] [see this](a%20b) and ==yellow== ![图](file.png)\r\n\n> _done_ [^2]\n\n[^2]: **source**";
    let mut d = Document::new(original);
    let sel = Selection {
        head: original.find("中间").unwrap(),
        anchor: original.find(" [^2]").unwrap(),
    };
    d.select(sel);
    d.clear_format();
    assert_eq!(
        d.source(),
        "## 开头 **first** 中间 last\n\n- [x] see this and yellow ![图](file.png)\r\n\n> done [^2]\n\n[^2]: **source**"
    );
    assert!(d.selected().starts_with("中间 last"));
    assert!(d.selected().ends_with("> done"));
    assert!(d.sel.head < d.sel.anchor);
    d.undo(false);
    assert_eq!(d.sel, sel);
    assert_eq!(d.source(), original);
    assert!(!d.can_undo(false));
}

#[test]
fn clear_partial_nested_emphasis_keeps_the_unselected_sides() {
    let original = "**第一个 *第二个 部分 第三个* 结尾**";
    let mut d = Document::new(original);
    let p = original.find("部分").unwrap();
    d.select(p..p + "部分".len());
    d.clear_format();
    assert_eq!(d.source(), "**第一个 *第二个*** 部分 ***第三个* 结尾**");
    assert_eq!(d.selected(), "部分");
    d.undo(false);
    d.to(p, false);
    d.clear_format();
    assert_eq!(d.source(), "第一个 第二个 部分 第三个 结尾");
    assert!(d.source()[d.cursor()..].starts_with("部分"));
    let mut d = Document::new("[before mid after](site.html)");
    d.select(8..11);
    d.clear_format();
    assert_eq!(d.source(), "[before](site.html) mid [after](site.html)");
    assert_eq!(d.selected(), "mid");
    let mut d = Document::new("**a中b**");
    d.select(3..6);
    d.clear_format();
    assert_eq!(d.source(), "**a**中**b**");
    assert_eq!(d.selected(), "中");
}

#[test]
fn clear_in_table_keeps_pipes_images_and_fenced_code() {
    let original = "| **A** | B |\n|---|---|\n| ``a|b`` | ![图](a) |\n\n```md\n**source**\n```\n\n\\*escaped\\*";
    let mut d = Document::new(original);
    d.select(0..d.len());
    d.clear_format();
    assert_eq!(
        d.source(),
        original.replace("**A**", "A").replace("``a|b``", "a\\|b")
    );
    d.to(2, false);
    assert_eq!(Table::current(&d).unwrap().rows[1].len(), 2);
    d.undo(false);
    assert_eq!(d.source(), original);
}

#[test]
fn sparse_navigation_does_not_materialize_absent_cells() {
    let width = 290;
    let table = format!(
        "|{}|\n|{}|\n{}",
        "h|".repeat(width - 1) + "h",
        "-|".repeat(width - 1) + "-",
        "| 行 |\n".repeat(1800)
    );
    let mut d = Document::new(&table);
    Table::jump(&mut d, 0, 1440, width - 1, false);
    let model = Table::current(&d).unwrap();
    assert_eq!(model.at, (1440, width - 1));
    assert_eq!(model.rows.iter().map(Vec::len).sum::<usize>(), width + 1800);
    assert!(Table::apply(&mut d, TableOp::Next));
    assert_eq!(d.selected(), "行");
    assert_eq!(Table::current(&d).unwrap().at, (1441, 0));
    assert!(Table::apply(&mut d, TableOp::Previous));
    assert_eq!(Table::current(&d).unwrap().at, (1440, width - 1));
    assert_eq!(d.source(), table);
    assert!(!d.dirty());
    d.input(None, "尾");
    let model = Table::current(&d).unwrap();
    assert_eq!(model.rows[1440][width - 1], "尾");
    assert_eq!(model.rows[1441], ["行"]);
    d.undo(false);
    assert_eq!(d.source(), table);
}

#[test]
fn ragged_tables_survive_column_moves_and_header_promotion() {
    let raw = "| A | B | C | D |\r\n| -- | --: | :--- | --- |\n| 一个 |\r\n| two | 行 |\n| a | b | c | d |\r\n\nend";
    let mut d = Document::new(raw);
    d.to(raw.find("一个").unwrap(), false);
    for (a, b) in [(0, 3), (3, 0), (2, 1), (1, 3)] {
        assert!(Table::reorder(&mut d, true, a, b));
        let mut values = vec!["一个", "", "", ""];
        let one = values.remove(a);
        values.insert(b, one);
        let mut t = Table::current(&d).unwrap();
        t.rows[1].resize(4, String::new());
        assert_eq!(t.rows[1], values);
        assert_eq!(t.delim.len(), 4);
        d.undo(false);
        assert_eq!(d.source(), raw);
    }
    assert!(Table::reorder(&mut d, false, 1, 0));
    let t = Table::current(&d).unwrap();
    assert_eq!(t.rows[0], ["一个", "", "", ""]);
    assert_eq!(t.rows[1], ["A", "B", "C", "D"]);
    assert_eq!(t.rows[2], ["two", "行"]);
    d.undo(false);
    for op in [
        TableOp::DeleteCol,
        TableOp::ColAfter,
        TableOp::Right,
        TableOp::Up,
    ] {
        assert!(Table::apply(&mut d, op));
        assert_eq!(Table::current(&d).unwrap().rows.len(), 4);
        assert!(d.source().ends_with("\r\n\nend"));
        d.undo(false);
        assert_eq!(d.source(), raw)
    }
}

#[test]
fn projected_word_count_and_source_character_count_stay_distinct() {
    use unicode_segmentation::UnicodeSegmentation;
    let original =
        "# 春天 **来了**\r\n- [x] [green hills](https://secret.local/text)\r\nMāori e\u{301} 👩‍💻";
    let mut d = Document::new(original);
    let mut counter = WordCounter::default();
    let counts = |c: &mut WordCounter, d: &Document| c.count(d, Features::default());
    let total = Counts {
        words: 8,
        chars: original.graphemes(true).count(),
    };
    assert_eq!(counts(&mut counter, &d), (total, None));
    let url = original.find("https").unwrap();
    d.select(url..url + "https://secret.local/text".len());
    assert_eq!(
        counts(&mut counter, &d),
        (
            total,
            Some(Counts {
                words: 0,
                chars: 25
            })
        )
    );
    let a = original.find('来').unwrap();
    let b = original.find("e\u{301}").unwrap();
    d.select(Selection { head: a, anchor: b });
    assert_eq!(
        counts(&mut counter, &d),
        (
            total,
            Some(Counts {
                words: 5,
                chars: original[a..b].graphemes(true).count()
            })
        )
    );
    d.select(0..d.len());
    assert_eq!(counts(&mut counter, &d), (total, Some(total)));
    d.select(b..d.len());
    assert_eq!(
        counts(&mut counter, &d).1,
        Some(Counts { words: 1, chars: 3 })
    );
    d.replace(0..0, "初夏\n\n");
    assert_eq!(counts(&mut counter, &d).0.words, 10);
    d.undo(false);
    assert_eq!(counts(&mut counter, &d).0, total);
    assert_eq!(
        counts(&mut counter, &Document::new("冬日")).0,
        Counts { words: 2, chars: 2 }
    );
}

#[test]
fn word_counter_cache_handles_changed_markdown_structure() {
    let mut counter = WordCounter::default();
    let mut d = Document::new("x\n```rs\n**hello**\n```\n\n:boat: !\n\n[i](demo)\n");
    let features = Features::default();
    for position in [0, 1, 2, 3, 8, 19, 20, 21, 10, 0] {
        d.replace(position..position, "\n");
        d.select(1..d.len() - 1);
        let measured = counter.count(&d, features);
        let mut freshly_opened = Document::new(&d.source());
        freshly_opened.select(d.sel);
        assert_eq!(
            measured,
            WordCounter::default().count(&freshly_opened, features)
        );
    }
    let d = Document::new(":smile: 水滴");
    assert_eq!(counter.count(&d, features).0.words, 2);
    assert_eq!(
        counter
            .count(
                &d,
                Features {
                    emoji: false,
                    ..features
                }
            )
            .0
            .words,
        3
    );
}

#[test]
fn case_mappings_preserve_source_boundaries() {
    use milktown::markdown::{LetterCase, Projection};
    for (original, case, visible) in [
        ("haß 雨季ı 🌱 ﬃ", LetterCase::Upper, "HASS 雨季I 🌱 FFI"),
        (
            "İSTANBUL Straße",
            LetterCase::Lower,
            "i\u{307}stanbul straße",
        ),
    ] {
        let mut p = Projection::raw(original, 3..3 + original.len(), 0);
        p.transform_case(case);
        assert_eq!(&p.text, visible);
        for i in original.char_indices().map(|t| t.0).chain([original.len()]) {
            assert_eq!(p.source_at(p.visible_at(i + 3)), i + 3);
        }
        for (i, _) in visible.char_indices() {
            assert!(original.is_char_boundary(p.source_at(i) - 3));
        }
    }
}

#[test]
fn yaml_return_at_document_start_preserves_eol_body_and_one_undo() {
    for (before, after) in [
        ("---", "---\n\n---\n"),
        (
            "\u{feff}---\r\n# Title  \n",
            "\u{feff}---\r\n\r\n---\r\n# Title  \n",
        ),
        ("---\n\nBody", "---\n\n---\n\nBody"),
    ] {
        let mut d = Document::new(before);
        d.to(3, false);
        d.enter(false, false, true);
        assert_eq!(d.disk_text(), after);
        assert_eq!(d.index.group(0), 0..3);
        assert_eq!(d.cursor(), 3 + d.eol.len());
        d.undo(false);
        assert_eq!(d.disk_text(), before);
        d.undo(true);
        assert_eq!(d.disk_text(), after);
    }
    let mut source = Document::new("---");
    source.to(3, false);
    source.enter(false, true, true);
    assert_eq!(source.source(), "---\n");
    let mut regular = Document::new("body\n\n---");
    regular.to(regular.len(), false);
    regular.enter(false, false, true);
    assert_eq!(regular.source(), "body\n\n---\n\n");
    assert_eq!(regular.index.lines[2].kind, Kind::Rule);
}
#[test]
fn quoted_and_indented_yaml_separators_are_not_document_boundaries() {
    let raw =
        "---\ntitle: '---'\ndescription: |\n  Three dashes\n  ---\n  still text\n...\n# Heading";
    let mut d = Document::new(raw);
    assert_eq!(d.index.group(0), 0..7);
    assert_eq!(d.index.outline().len(), 1);
    let at = raw.find("...").unwrap();
    d.replace(at..at + 3, "foo");
    assert_eq!(d.index.lines[0].kind, Kind::Rule);
    assert_eq!(d.index.lines, Index::new(&d.source()).lines);
}

#[test]
fn bilingual_shortcut_help_matches_every_bound_menu_command() {
    use milktown::{help, menus, settings::Prefs};
    for locale in ["简体中文", "English"] {
        let mut p = Prefs::default();
        p.set("locale", locale);
        let page = help::article("shortcuts", &p);
        let mut checked = 0;
        for entry in menus::all().filter(|e| !e.key.is_empty()) {
            let line = format!(
                "- {}　`` {} ``",
                entry.title(&p),
                menus::key_label(entry.key)
            );
            assert_eq!(
                page.lines().filter(|s| *s == line).count(),
                1,
                "{locale} {line}"
            );
            checked += 1;
        }
        assert!(checked >= 96);
    }
}

#[test]
fn export_toc_only_standalone_and_css_can_hide_levels() {
    use milktown::{export, settings::Prefs};
    let p = Prefs::default();
    let s = "# Note\n\n[ToC]\n\n###### Hidden\n\n\\[toc]\n\n`[toc]`\n\n**[toc]**\n\n[[toc]](https://example.org/)\n\n# Note";
    let html = export::body(s, &p, None, false);
    assert_eq!(
        html.matches("class=\"md-toc-content\"").count(),
        1,
        "{html}"
    );
    assert_eq!(html.matches("class=\"md-toc-item md-toc-h1\"").count(), 2);
    assert!(html.contains("class=\"md-toc-item md-toc-h6\"><a"));
    assert!(html.contains("href=\"#note-1\""));
    assert!(html.contains("<strong>[toc]</strong>"));
    assert!(html.contains("<code>[toc]</code>"));
    assert!(html.contains("<a href=\"https://example.org/\">[toc]</a>"));
    assert!(html.contains("<p>[toc]</p>"));
}

#[test]
fn toc_links_and_export_use_the_visible_heading_name() {
    use milktown::{export, settings::Prefs};
    let mut p = Prefs::default();
    let s = "[TOC]\n\n# H :grin: ==Mark== ##\n\nH :grin: ==Mark==\n---\n";
    let doc = Document::new(s);
    assert_eq!(doc.index.outline()[0].2, "H 😁 Mark");
    let html = export::body(s, &p, None, false);
    assert!(html.contains("href=\"#h--mark\">H 😁 Mark</a>"), "{html}");
    assert!(html.contains("href=\"#h--mark-1\">H 😁 Mark</a>"), "{html}");
    assert_eq!(doc.index.anchor("h--mark-1"), s.rfind("H :grin:"));
    p.set("emoji", false);
    let literal = export::body(s, &p, None, false);
    assert!(
        literal.contains("href=\"#h-grin-mark\">H :grin: Mark</a>"),
        "{literal}"
    );
}

#[test]
fn compact_atx_is_a_loose_mode_only_heading() {
    use milktown::{export, settings::Prefs};
    let s = "###Heading\r\n\r\n＃＃山海\r\n\r\n#######not-a-heading\r\n\r\n```text\r\n#literal\r\n```\r\n";
    let mut d = Document::new(s);
    assert_eq!(
        d.index.outline(),
        [
            (0, 3, "Heading".into()),
            (s.find('＃').unwrap(), 2, "山海".into())
        ]
    );
    d.to(s.find('山').unwrap(), false);
    d.heading(|_| 4);
    assert!(d.source().contains("＃＃＃＃山海"));
    assert_eq!(d.cursor(), d.source().find('山').unwrap());
    d.undo(false);
    assert_eq!(d.disk_text(), s);
    d.strict_markdown(true);
    assert!(d.index.outline().is_empty());
    assert_eq!(d.disk_text(), s);
    let mut p = Prefs::default();
    let html = export::body(s, &p, None, false);
    assert!(
        html.contains("<h3 id=\"heading\"") && html.contains("<h2 id=\"山海\""),
        "{html}"
    );
    assert!(html.contains("#######not-a-heading") && html.contains("#literal"));
    p.set("strict", true);
    let strict = export::body(s, &p, None, false);
    assert!(strict.contains("###Heading") && !strict.contains("<h3 "));
}

#[test]
fn strict_and_tolerant_list_depths_preserve_bytes_and_export_structure() {
    use milktown::{export, settings::Prefs};
    let raw = "10. north\r\n  1. inner\r\n  1. lower\r\n1. south";
    for strict in [false, true] {
        let mut d = Document::new(raw);
        d.strict_markdown(strict);
        let mut seq = lists::Sequences::new(strict);
        let m: Vec<_> = d
            .index
            .lines
            .iter()
            .map(|l| seq.advance(l))
            .map(|m| (m.level, m.number))
            .collect();
        if strict {
            assert_eq!(m, [(0, 10), (0, 11), (0, 12), (0, 13)])
        } else {
            assert_eq!(m, [(0, 10), (1, 1), (1, 2), (0, 11)])
        }
        d.to(d.len(), false);
        d.enter(false, false, true);
        assert!(
            d.source()
                .ends_with(if strict { "\r\n14. " } else { "\r\n12. " }),
            "{:?}",
            d.source()
        );
        d.undo(false);
        assert_eq!(d.disk_text(), raw);
        let mut p = Prefs::default();
        p.set("strict", strict);
        let html = export::body(raw, &p, None, false);
        assert_eq!(
            html.matches("<ol").count(),
            if strict { 1 } else { 2 },
            "{html}"
        );
        let loose = export::body("1. aaa\n\n  bbb", &p, None, false);
        assert_eq!(
            loose.find("bbb").unwrap() < loose.find("</li>").unwrap(),
            !strict,
            "{loose}"
        );
        let aligned = export::body("1. aaa\n\n   bbb", &p, None, false);
        assert!(aligned.find("bbb").unwrap() < aligned.find("</li>").unwrap());
    }
}
#[test]
fn soft_break_in_lists_carries_indent_and_resumes_parent_sequence() {
    for (raw, carry, next) in [
        ("3. a\r\n1. b", "\r\n   ", "\r\n5. "),
        ("- [x] done", "\n  ", "\n- [ ] "),
        ("10. bigger", "\n    ", "\n11. "),
        ("- first\n  + nested", "\n    ", "\n  + "),
        ("> - [x] step", "\n>   ", "\n> - [ ] "),
        ("> > remark", "\n> > ", "\n> > "),
        ("》 - [x] step", "\n》   ", "\n》 - [ ] "),
        ("> 7. 七", "\n>    ", "\n> 8. "),
    ] {
        let mut d = Document::new(raw);
        d.to(d.len(), false);
        d.enter(true, false, true);
        assert_eq!(d.source(), format!("{raw}{carry}"), "{raw:?}");
        d.insert("续行");
        d.enter(false, false, true);
        assert_eq!(d.source(), format!("{raw}{carry}续行{next}"), "{raw:?}");
        d.undo(false);
        assert_eq!(d.source(), format!("{raw}{carry}续行"));
    }
    let mut d = Document::new("- first");
    d.to(d.len(), false);
    d.enter(true, true, true);
    assert_eq!(d.source(), "- first\n");
}

#[test]
fn export_profile_names_order_and_identifiers_survive_language_changes() {
    use milktown::{export::profiles::*, settings::Prefs};
    let mut p = Prefs::default();
    let initial = list(&p);
    for entry in initial.iter().take(4) {
        assert!(rename_or_add(&mut p, Some(&entry.id), "", "renamed").is_err());
        for action in ["up", "down", "remove"] {
            assert!(modify(&mut p, &entry.id, action).is_none())
        }
    }
    assert!(modify(&mut p, &initial[4].id, "up").is_none());
    assert!(rename_or_add(&mut p, None, "pdf", "  hTmL  ").is_err());
    assert!(rename_or_add(&mut p, None, "not-known", "Unknown").is_err());
    assert_eq!(list(&p), initial);
    let id = rename_or_add(&mut p, None, "pdf", "投稿").unwrap();
    p.set(&format!("export.{id}.header"), "Page ${pageNo}");
    p.set("locale", "简体中文");
    assert_eq!(resolve(&p, &id).unwrap().title(&p), "投稿");
    assert_eq!(resolve(&p, "image").unwrap().title(&p), "图片");
    assert!(p.scoped("pdf").get("header").is_empty());
    modify(&mut p, &id, "up").unwrap();
    assert_eq!(p.scoped(&id).get("header"), "Page ${pageNo}");
    modify(&mut p, &id, "remove").unwrap();
    assert!(p.scoped(&id).get("header").is_empty());
    assert_eq!(list(&p), initial);
    let other = rename_or_add(&mut p, None, "html", "投稿").unwrap();
    assert_ne!(id, other);
    p.set("exportList", "invalid json");
    assert_eq!(list(&p), initial);
}
#[test]
fn export_destinations_and_extension_guards() {
    use milktown::{export::profiles::*, settings::Prefs};
    use std::path::Path;
    let mut p = Prefs::default();
    let current = Path::new("/tmp/documents/notes.md");
    let last = Path::new("/tmp/book.docx");
    assert_eq!(
        folder(&p, Some(current), Some(last)).as_deref(),
        last.parent()
    );
    p.set("exportLocation", "Current Folder");
    assert_eq!(
        folder(&p, Some(current), Some(last)).as_deref(),
        current.parent()
    );
    let template = templates().find(|t| t.kind == "pandoc").unwrap();
    for (s, extension) in [
        (".latex .tex", "latex"),
        ("", ""),
        ("../../../a", "out"),
        ("/tmp/out", "out"),
        ("MD", "MD"),
    ] {
        p.set("outputExtension", s);
        assert_eq!(template.ext(&p), extension);
    }
    p.set("exportLocation", "Custom");
    p.set("exportDirectory", "../bad");
    assert_eq!(folder(&p, Some(current), None).as_deref(), current.parent());
}

#[test]
fn tab_expansion_preserves_token_flags_and_source_offsets() {
    let code = "a\t首\tb\tc";
    for size in [0, 2, 4, 8] {
        let mut p = Projection::raw(code, 0..code.len(), BOLD);
        p.expand_tabs(size);
        assert!(!p.text.contains('\t'));
        for (at, c) in code.char_indices() {
            let offset = p.visible_at(at);
            assert_eq!(p.source_at(offset), at);
            if c == '\t' {
                let through = p.visible_at(at + 1);
                for target in offset..=through {
                    assert!([at, at + 1].contains(&p.source_at(target)));
                }
            }
        }
        assert!(p.spans.iter().all(|span| span.flags & BOLD != 0));
        assert_eq!(p.source_at(p.text.len()), code.len());
    }
}
#[test]
fn soft_breaks_have_independent_editor_and_export_preferences() {
    use milktown::{export, settings::Prefs};
    let mut p = Prefs::default();
    for edit in [false, true] {
        p.set("preserve", edit);
        for export in [false, true] {
            p.set("exportBreak", export);
            let html = export::body("line one\nline two\n\nnext  \nline", &p, None, false);
            assert_eq!(
                html.matches("<br").count(),
                if export { 2 } else { 1 },
                "{html}"
            );
        }
    }
}

#[test]
fn setext_creation_keeps_reverse_selection_and_local_endings() {
    let text = "前言\n\n第一章\r\n\r\n  ### New #  \n\n结尾";
    let mut d = Document::new(text);
    let first = text.find("第一章").unwrap();
    let end = text.find("New #  ").unwrap() + 7;
    let selection = Selection {
        anchor: end,
        head: first,
    };
    d.select(selection);
    d.heading_syntax(|_| 2, true);
    assert_eq!(
        d.source(),
        "前言\n\n第一章\r\n---\r\n\r\n  New  \n  ---\n\n结尾"
    );
    assert_eq!(d.selected(), "第一章\r\n---\r\n\r\n  New  ");
    assert_eq!(d.index.lines[2].kind, Kind::Heading(2));
    assert_eq!(d.index.lines[5].kind, Kind::Heading(2));
    d.undo(false);
    assert_eq!(d.source(), text);
    assert_eq!(d.sel, selection);
    d.to(first + "第一章".len(), false);
    d.heading_syntax(|_| 1, true);
    assert_eq!(d.cursor(), first + "第一章".len());
    assert!(d.source().contains("第一章\r\n===\r\n"));
    let mut empty = Document::new("");
    empty.heading_syntax(|_| 1, true);
    assert_eq!(empty.source(), "# ");
    let mut tail = Document::new("Final");
    tail.to(5, false);
    tail.heading_syntax(|_| 2, true);
    assert_eq!(tail.source(), "Final\n---");
    assert_eq!(tail.cursor(), 5);
}
#[test]
fn ordered_item_repeated_one_continues_physical_numbering_in_display() {
    let mut d = Document::new("First\r\nAgain\r\nLast");
    d.select(0..d.len());
    d.list_syntax(ListStyle::Ordered, "-", true);
    assert_eq!(d.source(), "1. First\r\n1. Again\r\n1. Last");
    d.to(d.len(), false);
    d.enter_syntax(false, false, true, true);
    assert_eq!(d.source(), "1. First\r\n1. Again\r\n1. Last\r\n1. ");
    d.insert("Item");
    d.enter_syntax(true, false, true, true);
    d.insert("continuation");
    d.enter_syntax(false, false, true, true);
    assert!(d.source().ends_with("1. Item\r\n   continuation\r\n1. "));
    d.insert("Five");
    d.enter(false, false, true);
    assert!(d.source().ends_with("1. Five\r\n6. "));
}

#[test]
fn unicode_markdown_mapping_can_be_disabled_independent_of_loose_headings() {
    use milktown::{export, settings::Prefs};
    let input = "＃ 标题\n\n##Compact\n\n【文档】（link.md） / [with space](a b.md)";
    let mut doc = Document::new(input);
    assert!(matches!(doc.index.lines[0].kind, Kind::Heading(1)));
    doc.markdown_options(false, false);
    assert_eq!(doc.index.lines[0].kind, Kind::Plain);
    assert_eq!(doc.index.lines[2].kind, Kind::Heading(2));
    let urls = |d: &Document| {
        d.index.lines[4]
            .marks
            .iter()
            .filter(|m| m.flags & LINK != 0)
            .count()
    };
    assert_eq!(urls(&doc), 1);
    doc.to(0, false);
    doc.insert("X");
    doc.undo(false);
    assert_eq!(urls(&doc), 1);
    let mut p = Prefs::default();
    p.set("remap", false);
    let html = export::body(input, &p, None, false);
    assert!(!html.contains("<h1"));
    assert!(html.contains("<h2"));
    assert!(html.contains("【文档】（link.md）"));
    assert!(html.contains("a%20b.md"));
    doc.markdown_options(false, true);
    assert_eq!(urls(&doc), 2);
    doc.markdown_options(true, true);
    assert_eq!(doc.index.lines[2].kind, Kind::Plain);
    assert_eq!(doc.disk_text(), input);
}

#[test]
fn latex_delimiters_are_opt_in_and_keep_original_ranges() {
    use milktown::{export, settings::Prefs};
    let input = "前 **粗** \\( a_1^2 -- \\text{三} \\)0 末\r\n\r\n\\[\r\nx \\ne 0\r\n\\]\r\n\r\n\\[y^3\\]\r\n";
    let mut p = Prefs::default();
    let mut d = Document::new(input);
    assert_eq!(d.index.lines[2].kind, Kind::Plain);
    assert!(!export::body(input, &p, None, false).contains("data-mt"));
    p.set("latexDelimiters", true);
    p.set("smartDash", true);
    d.apply_markdown(&p);
    assert!(!d.dirty());
    let line = &d.index.lines[0];
    let m = line.marks.iter().find(|m| m.flags == MATH).unwrap();
    assert_eq!(&line.raw[m.outer.clone()], r"\( a_1^2 -- \text{三} \)");
    assert_eq!(&line.raw[m.inner.clone()], r" a_1^2 -- \text{三} ");
    assert_eq!(d.index.lines[2].kind, Kind::MathStart);
    assert_eq!(d.index.lines[3].kind, Kind::Math);
    assert_eq!(d.index.lines[4].kind, Kind::MathEnd);
    assert_eq!(d.index.lines[6].kind, Kind::MathSingle);
    d.replace(
        input.find("a_1").unwrap()..input.find("a_1").unwrap() + 1,
        "β",
    );
    assert!(
        d.index.lines[0]
            .marks
            .iter()
            .any(|m| m.value.starts_with("β_1"))
    );
    d.undo(false);
    assert_eq!(d.disk_text(), input);
    assert_eq!(d.index.lines[4].kind, Kind::MathEnd);
    let html = export::body(input, &p, None, false);
    assert!(
        html.contains(r#"data-mt="inline">a_1^2 -- \text{三}</span>0"#),
        "{html}"
    );
    assert_eq!(html.matches("data-mt=\"math\"").count(), 2, "{html}");
    assert!(html.contains("x \\ne 0") && html.contains("y^3"), "{html}");
    p.set("latexDelimiters", false);
    d.apply_markdown(&p);
    assert_eq!(d.index.lines[2].kind, Kind::Plain);
    assert_eq!(d.disk_text(), input);
}

#[test]
fn latex_ranges_respect_literals_distinct_closers_and_real_dollars() {
    use milktown::{export, settings::Prefs};
    let mut p = Prefs::default();
    p.set("latexDelimiters", true);
    let sample = r#"`\(skip\)` \\(ignore\\) [link](a\(v\)) <!-- \(c\) --> \( \$5 \)\(x\)

```plain
\[
block
\]
\(code\)
```

\[
x
$$
y
\]"#;
    let mut d = Document::new(sample);
    d.apply_markdown(&p);
    let values = d.index.lines[0]
        .marks
        .iter()
        .filter(|m| m.flags == MATH)
        .map(|m| m.value.as_str())
        .collect::<Vec<_>>();
    assert_eq!(values, [r"\$5", "x"]);
    assert_eq!(d.index.lines[11].kind, Kind::Math);
    assert_eq!(d.index.lines[13].kind, Kind::MathEnd);
    let body = export::body(sample, &p, None, false);
    assert_eq!(body.matches("data-mt=\"inline\"").count(), 2, "{body}");
    assert!(
        body.contains(r"\(skip\)") && body.contains(r"\(code\)"),
        "{body}"
    );
    assert!(body.contains("x\n$$\ny"), "{body}");
    d = Document::new("  \\[");
    d.apply_markdown(&p);
    d.to(d.len(), false);
    d.enter(false, false, true);
    assert_eq!(d.source(), "  \\[\n  \n  \\]");
    d.insert("x");
    d.undo(false);
    assert_eq!(d.index.lines[2].kind, Kind::MathEnd);
}

#[test]
fn syntax_switches_preserve_explicit_links_code_and_plain_quotes() {
    use milktown::{export, settings::Prefs};
    let mut p = Prefs::default();
    let src = "> [!NOTE]\n> Content\n\nwww.page.test w@page.dev [link](https://page.dev)\n\n```math\nx\n```\n\n$$a$$";
    let mut d = Document::new(src);
    assert!(matches!(d.index.lines[1].kind, Kind::Alert(_)));
    let links = |d: &Document| {
        d.index.lines[3]
            .marks
            .iter()
            .filter(|m| m.flags & LINK != 0)
            .count()
    };
    assert_eq!(links(&d), 3);
    assert_eq!(
        export::body(src, &p, None, false)
            .matches("data-mt=\"math\"")
            .count(),
        2
    );
    for key in ["autoLinks", "alerts", "codeMath"] {
        p.set(key, false)
    }
    d.apply_markdown(&p);
    assert_eq!(links(&d), 1);
    assert_eq!(d.index.lines[1].kind, Kind::Quote);
    let body = export::body(src, &p, None, false);
    assert_eq!(body.matches("data-mt=\"math\"").count(), 1, "{body}");
    assert_eq!(body.matches("<a href=").count(), 1, "{body}");
    assert!(
        body.contains("[!NOTE]") && body.contains("language-math"),
        "{body}"
    );
    assert_eq!(d.disk_text(), src);
}
#[test]
fn soft_list_continuation_respects_selected_indent_style() {
    for (option, indent) in [(Some(2), "  "), (Some(0), "\t"), (None, "     ")] {
        let mut doc = Document::new("100. 中");
        doc.to(doc.len(), false);
        doc.enter_indented(true, false, true, false, option);
        assert_eq!(doc.source(), format!("100. 中\n{indent}"));
    }
}

#[test]
fn pandoc_extension_input_respects_blocks_and_raw_type() {
    use milktown::{export::profiles::Profile, settings::Prefs};
    let mut p = Prefs::default();
    for key in ["math", "codeMath", "latexDelimiters", "highlight"] {
        p.set(key, true)
    }
    let s = r#"---
title: '[toc]'
---

[toc]

#Alpha

## Same

## Same

A ==mark== and \(x+1\) and $y$.

```math
a^2+b^2=c^2
```

```txt
[toc]
==mark==
\(\alpha\)
```
"#;
    let mut profile = Profile {
        id: "user1".into(),
        kind: "pandoc".into(),
        name: "".into(),
    };
    for (raw, expect) in [
        ("mediawiki", "__TOC__"),
        ("latex", r"\tableofcontents"),
        ("html", r##"<a href="#same-1">Same</a>"##),
        ("markdown", "{=markdown}"),
        ("Auto", "- [Alpha](#alpha)"),
        ("none", "\n# Alpha"),
    ] {
        p.set("pandocRaw", raw);
        p.set("pandocTarget", "json");
        let result = profile.input(s.into(), &p);
        assert!(result.contains(expect), "missing {expect:?} in {result}");
        assert!(result.contains("title: '[toc]'"));
        assert!(result.ends_with("```txt\n[toc]\n==mark==\n\\(\\alpha\\)\n```\n"));
        assert!(result.contains("$$a^2+b^2=c^2$$"), "{result}");
        assert!(result.contains("and $x+1$ and $y$."), "{result}");
        assert!(
            result.contains(if raw == "html" {
                "<mark>mark</mark>"
            } else {
                "[mark]{.mark}"
            }),
            "{result}"
        );
    }
    profile.kind = "custom".into();
    assert_eq!(profile.input(s.into(), &p), s)
}
#[test]
fn markdown_profile_options_assemble_without_leaking_into_other_exports() {
    use milktown::{export::profiles, settings::Prefs};
    let mut p = Prefs::default();
    for (key, value) in [
        ("markdownRefs", "true"),
        ("markdownLocation", "section"),
        ("markdownIndent", "preserve"),
        ("markdownWrap", "auto"),
        ("markdownColumns", "96"),
        ("markdownWebTex", "true"),
    ] {
        p.set(&format!("export.markdown.{key}"), value);
    }
    let options = |kind: &str| {
        profiles::resolve(&p, kind)
            .unwrap()
            .program(
                &p.scoped(kind),
                "pandoc",
                None,
                std::path::Path::new("copy.md"),
            )
            .unwrap()
            .get_args()
            .map(|s| s.to_string_lossy().to_string())
            .collect::<Vec<_>>()
    };
    let md = options("markdown");
    let other = options("docx");
    for opt in [
        "--reference-links",
        "--reference-location=section",
        "--wrap=auto",
        "--columns=96",
        "--preserve-tabs",
        "--math-method=webtex",
    ] {
        assert!(md.iter().any(|arg| arg == opt), "{md:?}");
        assert!(!other.iter().any(|arg| arg == opt))
    }
    assert!(!md.iter().any(|arg| arg.starts_with("--tab-stop")));
}
