use super::{Editor, Harness, Start, px, size};
use crate::parity::files_picker::pick;
use gpui::AppContext;
use milktown::{
    editor::Runtime,
    export::{make_request, profiles},
    settings::SETTINGS,
    theme::Theme,
};
use serde_json::Value;
use std::{fs, path::Path};

pub(super) fn exercise(h: &mut Harness, home: &Path) -> anyhow::Result<()> {
    h.click(70., 244., false);
    paper(h);
    image(h);
    markdown(h);
    metadata(h);
    themes(h, home)?;
    destinations(h, home)?;
    writer(h, home)?;
    saved_variant(h)?;
    templates(h);
    Ok(())
}

fn paper(h: &mut Harness) {
    h.click(245., 72., false);
    h.click(508., 187., false);
    submit(h, "127");
    let pdf = request(h, "pdf");
    assert_eq!(pdf["width"], 360);
    assert_eq!(pdf["height"], 842);
    h.click(598., 187., false);
    submit(h, "254");
    assert_eq!(request(h, "pdf")["height"], 720);
    assert_eq!(request(h, "pdf")["width"], 360);
    h.pass("settings_pdf_custom_paper_uses_millimeters_and_keeps_the_other_dimension");

    for (input, message) in [
        ("三", "请输入数字"),
        ("49", "有效范围"),
        ("1201", "有效范围"),
    ] {
        edit(h, "paperWidth", input);
        h.apply(|ed, _, _| assert!(ed.visible_notice().unwrap().starts_with(message)));
        assert_eq!(request(h, "pdf")["width"], 360);
    }
    edit(h, "margin", "12.7");
    for v in request(h, "pdf")["margins"].as_array().unwrap() {
        assert!((v.as_f64().unwrap() - 36.).abs() < 0.01);
    }
    edit(h, "header", "第 ${pageNo} 页");
    edit(h, "footer", "共 ${pageCount} 页");
    let pdf = request(h, "pdf");
    assert_eq!(pdf["header"], "第 ${pageNo} 页");
    assert_eq!(pdf["footer"], "共 ${pageCount} 页");
    assert_eq!(request(h, "html")["header"], "");
    h.pass("settings_pdf_rejects_invalid_dimensions_keeps_decimal_margins_and_scopes_headers");

    for (name, width, height) in [
        ("Letter", 612, 792),
        ("Legal", 612, 1008),
        ("A3", 842, 1191),
        ("A5", 420, 595),
        ("B5", 499, 709),
    ] {
        h.act(&format!("preset:choose:page:{name}"));
        let pdf = request(h, "pdf");
        assert_eq!(pdf["width"], width, "{name}");
        assert_eq!(pdf["height"], height, "{name}");
    }
    for (name, margins) in [
        ("Narrow", [36., 36., 36., 36.]),
        ("Normal", [72., 72., 72., 72.]),
        ("Wide", [72., 72., 144., 144.]),
    ] {
        h.act(&format!("preset:choose:marginType:{name}"));
        let pdf = request(h, "pdf");
        for (i, expected) in margins.into_iter().enumerate() {
            assert!(
                (pdf["margins"][i].as_f64().unwrap() - expected).abs() < 0.01,
                "{name}"
            );
        }
    }
    h.pass("settings_pdf_paper_presets_and_asymmetric_wide_margins_use_points");
}

fn request(h: &mut Harness, kind: &str) -> Value {
    h.apply(|ed, _, _| {
        make_request(
            "# 标题",
            &ed.prefs.scoped(kind),
            &ed.theme,
            None,
            None,
            kind,
            "草稿",
        )
    })
}

fn submit(h: &mut Harness, value: &str) {
    h.apply(|ed, _, _| assert!(ed.active_dialog().is_some(), "expected input for {value}"));
    h.key("cmd-a");
    h.text(value);
    h.key("enter");
}

fn edit(h: &mut Harness, field: &str, value: &str) {
    h.act(&format!("preset:edit:{field}"));
    submit(h, value);
}

fn choose(h: &mut Harness, field: &str, steps: i32) {
    h.act(&format!("preset:edit:{field}"));
    for _ in 0..steps.abs() {
        h.key(if steps > 0 { "down" } else { "up" });
    }
    h.key("enter");
}

fn image(h: &mut Harness) {
    h.click(244., 144., false);
    choose(h, "imageFormat", 1);
    edit(h, "imageWidth", "719.6");
    edit(h, "imageFont", "33.1");
    choose(h, "imageQuality", -1);
    let image = request(h, "image");
    assert_eq!(image["width"], 720);
    assert_eq!(image["size"], 33.);
    assert_eq!(image["imageFormat"], "JPEG");
    assert_eq!(image["quality"], "Best");
    edit(h, "imageWidth", "8001");
    edit(h, "imageFont", "7");
    let image = request(h, "image");
    assert_eq!(image["width"], 720);
    assert_eq!(image["size"], 33.);
    h.pass("settings_image_jpeg_size_rounding_and_validation_keep_the_last_valid_values");
}

fn markdown(h: &mut Harness) {
    h.act("preset:select:markdown");
    choose(h, "markdownSpec", 3);
    choose(h, "markdownEol", -1);
    choose(h, "markdownLocation", 1);
    h.apply(|ed, _, _| {
        let md = ed.prefs.scoped("markdown");
        assert_eq!(md.get("markdownSpec"), "markdown");
        assert_eq!(md.get("markdownEol"), "crlf");
        assert_eq!(md.get("markdownLocation"), "section");
    });
    h.pass("settings_markdown_variants_windows_line_endings_and_section_references");

    let value = |h: &mut Harness, key: &str| {
        h.apply(|ed, _, _| ed.prefs.scoped("markdown").get(key).to_owned())
    };
    h.act("preset:edit:wrap-preserve");
    assert_eq!(value(h, "markdownWrap"), "preserve");
    h.act("preset:edit:wrap-preserve");
    assert_eq!(value(h, "markdownWrap"), "none");
    h.act("preset:edit:wrap-hard");
    edit(h, "markdownColumns", "32");
    edit(h, "markdownColumns", "0");
    assert_eq!(value(h, "markdownWrap"), "auto");
    assert_eq!(value(h, "markdownColumns"), "32");
    choose(h, "markdownIndent", 2);
    assert_eq!(value(h, "markdownIndent"), "preserve");
    choose(h, "markdownIndent", 1);
    submit(h, "6");
    assert_eq!(value(h, "markdownIndent"), "6");
    h.act("set:locale:English");
    h.act("preset:choose:markdownIndent:custom");
    submit(h, "33");
    assert_eq!(value(h, "markdownIndent"), "6");
    h.act("preset:edit:markdownAscii");
    h.act("set:locale:简体中文");
    h.pass("settings_markdown_custom_tab_width_column_limits_and_exclusive_wrapping");
}

fn metadata(h: &mut Harness) {
    h.click(244., 98., false);
    edit(h, "appendHead", "<meta charset=\"utf-8\">");
    edit(h, "appendBody", "<footer>默认</footer>");
    let source =
        "---\ntitle: 章节\nsidebar: no\nappend-body-extra: |\n  <aside>附注</aside>\n---\n正文";
    h.act("preset:edit:htmlSidebar");
    let preview = |h: &mut Harness, source: &str| {
        h.apply(|ed, _, _| {
            make_request(
                source,
                &ed.prefs.scoped("html"),
                &ed.theme,
                None,
                None,
                "html",
                "草稿",
            )
        })
    };
    let plain = preview(h, source);
    assert_eq!(plain["title"], "草稿");
    assert_eq!(plain["appendBody"], "<footer>默认</footer>");
    assert_eq!(plain["sidebar"], true);
    h.act("preset:edit:exportYaml");
    let html = preview(h, source);
    assert_eq!(html["sidebar"], false);
    assert_eq!(
        preview(h, "---\nsidebar: sometimes\n---\n正文")["sidebar"],
        true
    );
    assert_eq!(html["title"], "章节");
    assert_eq!(html["appendHead"], "<meta charset=\"utf-8\">");
    assert_eq!(
        html["appendBody"],
        "<footer>默认</footer>\n<aside>附注</aside>\n"
    );
    h.pass("settings_styled_html_combines_yaml_and_configured_markup");

    let keep = preview(h, "---\nappend-body: |+\n  <p>尾注</p>\n\n---\n正文");
    assert_eq!(keep["appendBody"], "<p>尾注</p>\n\n");
    h.act("set:author:作者");
    h.act("set:subject:归档");
    h.act("set:firstIndent:true");
    let html = preview(
        h,
        "---\n# Note\nproject:\n  summary: >-\n    first\n    line\n  status: ready\nkeywords: [Doc, 'A, B']\ntags: [Ignore]\nbad key: discard\n---\n正文",
    );
    assert_eq!(html["variables"]["project.summary"], "first line");
    assert_eq!(html["variables"]["project.status"], "ready");
    assert!(html["variables"]["bad key"].is_null());
    assert_eq!(
        html["metadata"]["keywords"],
        serde_json::json!(["Doc", "A, B"])
    );
    assert_eq!(html["variables"]["author"], "作者");
    assert_eq!(html["metadata"]["subject"], "归档");
    assert!(html["css"].as_str().unwrap().contains("text-indent:2em"));
    assert_eq!(
        preview(h, "---\nauthor: 第一作者\n---\n正文")["metadata"]["author"],
        "第一作者"
    );
    h.pass("settings_html_nested_variables_primary_keywords_and_author_fallback");

    let mut deep = String::from("---\n");
    for depth in 0..48 {
        deep.push_str(&"  ".repeat(depth));
        deep.push_str("item:\n");
    }
    deep.push_str("title: 概览\n---\n末段");
    let html = preview(h, &deep);
    assert_eq!(html["title"], "概览");
    assert_eq!(html["content"], "<p>末段</p>\n");
    h.pass("settings_deep_metadata_does_not_swallow_the_document_title_or_body");
}

fn themes(h: &mut Harness, home: &Path) -> anyhow::Result<()> {
    let dir = home.join("Themes");
    fs::create_dir(&dir)?;
    for name in [
        "Notes.css",
        "Notes.user.css",
        ".hidden.css",
        "base.user.css",
        "github.css",
    ] {
        fs::write(dir.join(name), "")?;
    }
    // Cycling a localized preference must keep the export format and filename
    // extension in sync, including when a local theme follows the built-ins.
    let mut p = h.apply(|ed, _, _| ed.prefs.scoped("image"));
    let theme = SETTINGS.iter().find(|s| s.key == "theme").unwrap();
    let format = SETTINGS.iter().find(|s| s.key == "imageFormat").unwrap();
    p.set("theme", "Whitey");
    p.cycle(theme);
    assert_eq!(p.theme(false), "Notes");
    p.cycle(theme);
    p.cycle(format);
    let current = Theme::from_prefs(&p, false);
    let image = make_request("图", &p, &current, None, None, "image", "草稿");
    assert_eq!(current.name, "GitHub");
    assert_eq!(image["imageFormat"], "PNG");
    assert_eq!(profiles::resolve(&p, "image").unwrap().ext(&p), "png");
    h.pass("settings_cycling_local_themes_and_image_formats_preserves_export_extension");

    // The last selectable item is Notes. Overrides, hidden files and built-in
    // names with different capitalization must not add more menu entries.
    choose(h, "exportTheme", -1);
    h.apply(|ed, _, _| assert_eq!(ed.prefs.scoped("html").get("exportTheme"), "Notes"));
    choose(h, "exportTheme", 1);
    h.apply(|ed, _, _| assert_eq!(ed.prefs.scoped("html").get("exportTheme"), "Current"));
    fs::remove_dir_all(dir)?;
    choose(h, "exportTheme", 4);
    assert_eq!(request(h, "html")["dark"], true);
    assert_eq!(request(h, "pdf")["dark"], false);
    h.pass("settings_export_theme_omits_overrides_and_keeps_night_html_separate_from_pdf");
    h.act("preset:select:plain");
    edit(h, "appendBody", "<p>无样式</p>");
    let plain = request(h, "plain");
    assert_eq!(plain["sidebar"], false);
    assert_eq!(plain["appendBody"], "<p>无样式</p>");
    assert_eq!(request(h, "html")["appendBody"], "<footer>默认</footer>");
    h.pass("settings_plain_html_does_not_inherit_styled_sidebar_and_markup");
    Ok(())
}

fn destinations(h: &mut Harness, home: &Path) -> anyhow::Result<()> {
    let folder = home.join("导出文件");
    fs::create_dir(&folder)?;
    h.click(245., 43., false);
    choose(h, "exportLocation", -1);
    pick(h, "preset:browse:exportDirectory", &[&folder]);
    pick(h, "preset:browse:exportDirectory", &[]);
    assert_eq!(
        h.apply(|ed, _, _| profiles::folder(&ed.prefs, None, None)),
        Some(folder.canonicalize()?)
    );
    let css = folder.join("阅读 设置.css");
    fs::write(&css, "h1 {color: navy}")?;
    h.act("preset:select:epub");
    pick(h, "preset:browse:epubCSS", &[&css]);
    let css = css.canonicalize()?;
    h.apply(|ed, _, _| {
        assert_eq!(Path::new(ed.prefs.scoped("epub").get("epubCSS")), css);
        assert!(ed.prefs.scoped("docx").get("epubCSS").is_empty());
    });
    h.pass("settings_folder_cancel_keeps_destination_and_stylesheet_belongs_only_to_epub");
    Ok(())
}

fn writer(parent: &mut Harness, home: &Path) -> anyhow::Result<()> {
    const SOURCE: &str =
        "# 标题\n\nThe first note has one two three four five six seven eight nine ten.\n";
    let doc = home.join("目录 月报.md");
    fs::write(&doc, SOURCE)?;
    let mut h = Harness::new();
    // The interactive harness does not persist test preferences. Start a fresh
    // writer with the exact settings that were confirmed in the pane.
    let prefs = parent.apply(|ed, _, _| ed.prefs.clone());
    h.cx.update(|app| app.set_global(Runtime::new(prefs, true)));
    h.win = h.cx.open_window(size(px(840.), px(620.)), |w, app| {
        app.new(|cx| Editor::new(Start::Path(doc.clone()), w, cx))
    })?;
    h.draw();
    h.key("cmd-up");
    let cursor = h.apply(|ed, _, _| ed.doc.cursor());
    h.act("export");
    h.key("down");
    h.key("escape");
    assert_eq!(h.apply(|ed, _, _| ed.doc.cursor()), cursor);
    h.key("down");
    assert!(h.apply(|ed, _, _| ed.doc.cursor()) > cursor);
    pick(&mut h, "export-markdown", &[&doc]);
    assert_eq!(fs::read_to_string(&doc)?, SOURCE);
    assert!(h.apply(|ed, _, _| ed.disabled("export-again")));
    parent.pass("settings_export_menu_keeps_the_caret_and_refuses_the_source_as_destination");

    let Some(tool) = std::env::var_os("MILKTOWN_PANDOC") else {
        return Ok(());
    };
    h.act(&format!("set:pandoc:{}", tool.to_string_lossy()));
    let output = home.join("导出文件/副本.md");
    pick(&mut h, "export-markdown", &[]);
    assert!(!output.exists());
    pick(&mut h, "export-markdown", &[&output]);
    let text = fs::read_to_string(&output)?;
    assert!(
        text.is_ascii() && text.starts_with("# &#26631;&#39064;"),
        "{text}"
    );
    assert!(text.contains("\r\n\r\nThe first note"));
    assert!(!text.replace("\r\n", "").contains('\n'));
    assert!(text.lines().all(|s| s.len() <= 32));
    assert!(text.ends_with("ten.\r\n"));
    assert_eq!(fs::read_to_string(&doc)?, SOURCE);
    assert_eq!(h.source(), SOURCE);
    parent.pass("settings_pandoc_export_applies_ascii_crlf_and_column_width_to_the_written_file");
    Ok(())
}

fn templates(h: &mut Harness) {
    h.act("preset:select:custom");
    edit(h, "command", "/bin/cat");
    edit(h, "commandArgs", "-- \"${currentPath}\"");
    choose(h, "customDestination", -1);
    h.act("preset:edit:showOutput");
    h.apply(|ed, _, _| {
        let p = ed.prefs.scoped("custom");
        let custom = profiles::resolve(&p, "custom").unwrap();
        assert_eq!(custom.destination(&p), "None");
        assert!(p.on("showOutput"));
        let cmd = custom
            .program(&p, "", Some(Path::new("sample draft.md")), Path::new(""))
            .unwrap();
        assert_eq!(cmd.get_program(), "/bin/cat");
        assert_eq!(
            cmd.get_args().collect::<Vec<_>>(),
            ["--", "sample draft.md"]
        );
    });
    h.pass("settings_custom_program_no_destination_and_spaces_in_arguments");

    h.act("preset:select:latexpdf");
    edit(h, "pdfEngine", "lualatex");
    h.act("preset:select:rtf");
    edit(h, "pandocExtra", "--metadata 'title=RTF'");
    h.act("preset:select:docx");
    h.act("preset:edit:referenceDoc");
    h.text("draft.docx");
    h.key("escape");
    h.apply(|ed, _, _| {
        assert_eq!(ed.prefs.scoped("latexpdf").get("pdfEngine"), "lualatex");
        assert_eq!(
            ed.prefs.scoped("rtf").get("pandocExtra"),
            "--metadata 'title=RTF'"
        );
        let docx = ed.prefs.scoped("docx");
        assert_eq!(docx.get("referenceDoc"), "");
        assert_eq!(docx.get("pandocExtra"), "");
    });
    h.pass("settings_latex_pdf_engine_rtf_options_and_cancelled_word_reference_stay_separate");

    h.click(223., 458., false);
    h.click(351., 150., false);
    h.key("up");
    h.key("up");
    h.key("enter");
    h.key("enter");
    submit(h, "网页演示");
    edit(h, "pandocTarget", "html");
    choose(h, "pandocRaw", -1);
    h.apply(|ed, _, _| {
        let entries = profiles::list(&ed.prefs);
        let added = entries.last().unwrap();
        assert_eq!(added.kind, "pandoc");
        assert_eq!(added.title(&ed.prefs), "网页演示");
        let p = ed.prefs.scoped(&added.id);
        assert_eq!(added.ext(&p), "html");
        assert_eq!(p.get("pandocTarget"), "html");
        assert_eq!(p.get("pandocRaw"), "none");
        assert_eq!(p.get("pandocExtra"), "");
    });
    h.pass("settings_create_pandoc_profile_with_its_own_target_and_raw_format");
}

fn saved_variant(parent: &mut Harness) -> anyhow::Result<()> {
    // A saved Pandoc writer can have extensions not listed in the variant menu.
    let mut prefs = parent.apply(|ed, _, _| ed.prefs.clone());
    prefs.set("export.markdown.markdownSpec", "markdown+pipe_tables");
    let mut h = Harness::new();
    h.cx.update(|app| app.set_global(Runtime::new(prefs, true)));
    h.win = h.cx.open_window(size(px(720.), px(480.)), |w, app| {
        app.new(|cx| Editor::new(Start::SettingsAt(4), w, cx))
    })?;
    h.draw();
    h.act("preset:select:markdown");
    h.act("preset:edit:markdownSpec");
    h.key("down");
    h.key("escape");
    let p = h.apply(|ed, _, _| ed.prefs.scoped("markdown"));
    let cmd = profiles::resolve(&p, "markdown")
        .unwrap()
        .program(&p, "pandoc", None, Path::new("表格.md"))
        .unwrap();
    let args = cmd.get_args().collect::<Vec<_>>();
    assert!(
        args.windows(2)
            .any(|pair| pair == ["-t", "markdown+pipe_tables"])
    );
    parent.pass("settings_cancel_variant_menu_preserves_saved_pandoc_extensions");
    Ok(())
}
