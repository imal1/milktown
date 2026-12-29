use milktown::{document::Document, export, markdown::*, settings::Prefs};

#[test]
fn fragment_navigation_skips_code_and_handles_existing_numbered_titles_and_html_ids() {
    let source = "# Part\n# Part-1\n# Part\n\n~~~html\n<div id='A+B'>example</div>\n~~~\n\n<section>\n  <span id='A+B'>Here</span>\n</section>";
    let index = Index::new(source);
    assert_eq!(index.anchor(""), Some(0));
    assert_eq!(index.anchor("PART-1"), source.find("# Part-1"));
    assert_eq!(index.anchor("part-2"), source.rfind("# Part"));
    assert_eq!(index.anchor("A%2BB"), source.find("<span"));
    assert_eq!(index.anchor("a+b"), source.find("<span"));
    assert_eq!(index.anchor("missing"), None);
}

#[test]
fn link_replacement_keeps_titles_and_uses_source_offsets_after_decoding_the_url() {
    let raw = r#"[图](目录/(a)\(x\)?a=1&amp;b=2 "说明")"#;
    let mut doc = Document::new(&format!("开头 {raw} 尾"));
    let range = doc
        .index
        .link_target(raw, "开头 ".len(), "图", "目录/(a)(x)?a=1&b=2")
        .unwrap();
    doc.replace(range, "new.md");
    assert_eq!(doc.source(), r#"开头 [图](new.md "说明") 尾"#);
    doc.undo(false);
    assert_eq!(doc.source(), format!("开头 {raw} 尾"));
}

#[test]
fn reference_image_replacement_changes_only_the_matching_definition_and_rejects_a_stale_url() {
    let label = "![封面][photo]";
    let source = "![封面][photo]\r\n\r\n[other]: old.png\n[Photo]: old.png \"封面\"\n";
    let mut doc = Document::new(source);
    let target = doc.index.link_target(label, 0, "封面", "old.png").unwrap();
    doc.replace(target, "cover.png");
    assert_eq!(
        doc.source(),
        "![封面][photo]\r\n\r\n[other]: old.png\n[Photo]: cover.png \"封面\"\n"
    );
    assert_eq!(doc.index.link_target(label, 0, "封面", "old.png"), None);
    assert_eq!(doc.index.resolve_ref("photo"), Some("cover.png"));
}

#[test]
fn image_attributes_accept_matching_cjk_quotes_and_discard_invalid_sizes() {
    for (open, close) in [("「", "」"), ("『", "』"), ("“", "”"), ("‘", "’")] {
        let tag = format!("<img src={open}茶 园.png{close} width={open}120{close}>");
        assert_eq!(attr(&tag, "src"), Some("茶 园.png"));
        assert_eq!(image_size(&tag, (640., 320.), 400.), (120., 60.));
        assert_eq!(
            punctuation::document(&tag, false),
            r#"<img src="茶 园.png" width="120">"#
        );
        assert_eq!(punctuation::document(&tag, true), tag);
    }
    assert_eq!(attr("<img =broken src='x'>", "src"), None);
    assert_eq!(attr("<img src=『unfinished>", "src"), None);
    let tag = "<img src='x' style='width:0; height:-20px; zoom:NaN'>";
    assert_eq!(image_size(tag, (640., 320.), 400.), (400., 200.));
}

#[test]
fn smart_export_keeps_double_hyphens_in_bare_urls_and_only_replaces_prose() {
    let urls = "https://a.example/a--b www.example.org/one---two";
    assert_eq!(punctuation::smart_export(urls, true, true), urls);
    let mixed = format!("\"go\" -- {urls} ...");
    assert_eq!(
        punctuation::smart_export(&mixed, true, true),
        format!("“go” – {urls} …")
    );
}

#[test]
fn display_case_and_tab_expansion_keep_link_syntax_and_emoji_source_positions() {
    let source = "[NAME](Docs/FAQ.md)\tOK";
    let doc = Document::new(source);
    let mut view = joined(&doc.index.lines, Some(2), Features::default());
    view.transform_case(LetterCase::Lower);
    assert_eq!(view.text, "[name](Docs/FAQ.md)\tok");
    view.expand_tabs(4);
    assert_eq!(view.text, "[name](Docs/FAQ.md) ok");
    view.expand_tabs(8);
    assert_eq!(view.text, "[name](Docs/FAQ.md) ok");
    assert_eq!(
        view.source_at(view.text.find("ok").unwrap()),
        source.find("OK").unwrap()
    );

    let source = "a:cat:\tstraße";
    let doc = Document::new(source);
    let mut view = joined(&doc.index.lines, None, Features::default());
    view.expand_tabs(4);
    view.transform_case(LetterCase::Upper);
    assert_eq!(view.text, "A🐱  STRASSE");
    assert_eq!(view.source_at("A🐱".len()), source.find('\t').unwrap());
    assert_eq!(view.source_at("A🐱  ".len()), source.find('s').unwrap());
    assert_eq!(doc.source(), source);
}

#[test]
fn inline_html_placeholder_links_keep_the_label_and_unfinished_images_editable() {
    let source = "A <a title='preview'>Label</a> <img alt='missing'> B";
    let doc = Document::new(source);
    let view = joined(&doc.index.lines, None, Features::default());
    assert_eq!(view.text, "A Label <img alt='missing'> B");
    assert_eq!(view.source_at(2), source.find("Label").unwrap());
    assert_eq!(doc.source(), source);
}

#[test]
fn trailing_backslash_marks_a_hard_break_and_reappears_at_the_caret() {
    let source = "ab\\\r\ncd";
    let doc = Document::new(source);
    let view = joined(&doc.index.lines, None, Features::default());
    assert_eq!(view.text, "ab\u{200b}cd");
    assert_eq!(view.source_at(2), 2);
    assert_eq!(view.source_at("ab\u{200b}".len()), 5);
    let focused = joined(&doc.index.lines, Some(3), Features::default());
    assert_eq!(focused.text, "ab\\\u{200b}cd");
    assert_eq!(doc.disk_text(), source);
}

#[test]
fn themed_list_labels_continue_after_z_and_can_be_hidden() {
    assert_eq!(lists::label("lower-alpha", 26), "z.");
    assert_eq!(lists::label("lower-latin", 27), "aa.");
    assert_eq!(lists::label("upper-alpha", 52), "AZ.");
    assert_eq!(lists::label("none", 3), "");
}

#[test]
fn nested_equations_number_outer_rows_once_and_resolve_formatted_tags() {
    let source = r"$$\begin{align}A&=\begin{matrix}1\\2\end{matrix}\label{m}\\B&=2\tag{\mathrm{B}}\label{b}\end{align}$$

$$\begin{equation}\alpha=3\label{eq:\alpha}\end{equation}$$";
    let index = Index::new(source);
    let equations = math::Equations::collect(&index, "AMS", false);
    let first = equations.block(0, "");
    assert!(first.contains(r"\begin{matrix}1\\2\end{matrix}"));
    assert_eq!(first.matches(r"\tag{").count(), 2);
    assert_eq!(
        equations.resolve(r"\ref{m}, \eqref{b}, \eqref{eq:\alpha}"),
        r"1, (\mathrm{B}), (2)"
    );
    assert_eq!(equations.resolve(r"\eqref{unknown}"), r"\eqref{unknown}");
}

#[test]
fn tex_definitions_ignore_braces_in_comments_and_apply_only_to_later_equations() {
    let source = r"$$
\newcommand\field[1]{% } ignored
\mathbb{#1}}
\newenvironment{pair}{(}{)}
$$

$\field{R}$";
    let index = Index::new(source);
    let equations = math::Equations::collect(&index, "All", false);
    assert!(!equations.block(0, "").contains(r"\tag"));
    assert_eq!(equations.inline(0, r"\field{R}"), r"\field{R}");
    let later = equations.inline(6, r"\field{R}");
    assert!(later.contains(r"\newcommand\field[1]"));
    assert!(later.contains(r"\mathbb{#1}}"));
    assert!(later.contains(r"\newenvironment{pair}{(}{)}"));
    assert!(later.ends_with(r"\field{R}"));
}

#[test]
fn incomplete_tex_commands_remain_in_the_edited_block_without_leaking_to_the_next() {
    for fragment in [
        r"\newcommand\",
        r"\newcommand\field",
        r"\newcommand{\field}{\mathbb{R}",
        r"x\tag{unclosed",
    ] {
        let source = format!("$${fragment}$$\n\n$$y$$");
        let equations = math::Equations::collect(&Index::new(&source), "None", false);
        assert_eq!(equations.block(0, ""), fragment);
        assert_eq!(equations.block(2, ""), "y");
        assert_eq!(equations.inline(2, r"\field"), r"\field");
    }
}

#[test]
fn latex_export_distinguishes_disabled_inline_math_from_display_equations() {
    let mut prefs = Prefs::default();
    prefs.set("latexDelimiters", true);
    prefs.set("math", false);
    let prose = r"inline \(x\)";
    let html = export::body(prose, &prefs, None, false);
    assert!(!html.contains("data-mt"), "{html}");
    assert!(html.contains("inline (x)"), "{html}");
    let html = export::body(r"\[y^2\]", &prefs, None, false);
    assert!(html.contains(r#"data-mt="math">y^2"#), "{html}");
}

#[test]
fn zenuml_export_supplies_exactly_one_diagram_header() {
    let mut prefs = Prefs::default();
    prefs.set("diagrams", true);
    for content in ["A->B: hello", "zenuml\nA->B: hello"] {
        let source = format!("~~~zenuml\n{content}\n~~~");
        let html = export::body(&source, &prefs, None, false);
        assert!(
            html.contains("data-mt=\"mermaid\">zenuml\nA-&gt;B: hello"),
            "{html}"
        );
    }
}

#[test]
fn incomplete_comments_stay_visible_while_the_author_types() {
    for raw in ["before <!--> after", "before <!---> after"] {
        let doc = Document::new(raw);
        let view = joined(&doc.index.lines, None, Features::default());
        assert_eq!(view.text, raw);
        assert_eq!(
            view.source_at(view.text.find("after").unwrap()),
            raw.find("after").unwrap()
        );
    }
}

#[test]
fn multiline_legacy_math_is_exported_once_before_the_trailing_number() {
    let raw = "A $x+\ny$2 and $ z $ end";
    let output = math::legacy_export(raw, true);
    assert_eq!(output, "A $x+\ny$2 and $z$ end");
    let mut prefs = Prefs::default();
    prefs.set("legacyMath", true);
    let html = export::body(raw, &prefs, None, false);
    assert_eq!(html.matches("data-mt=\"inline\"").count(), 2, "{html}");
    assert!(html.contains("x+\ny</span>2"), "{html}");
}
