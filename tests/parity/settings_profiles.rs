//! Public export contracts shared by the settings preview and the export worker.
use milktown::{export::profiles, settings::Prefs};
use std::path::Path;

#[test]
fn extra_pandoc_arguments_cannot_redirect_the_selected_path() {
    let mut p = Prefs::default();
    let md = profiles::resolve(&p, "markdown").unwrap();
    for args in ["-o other.md", "--output=other.md", "-- other.md"] {
        p.set("pandocExtra", args);
        let error = md
            .program(&p, "pandoc", None, Path::new("selected.md"))
            .unwrap_err();
        assert_eq!(error, "Choose the output file in the save dialog");
    }
}

#[test]
fn offline_html_keeps_heading_text_but_strips_blocked_links_and_images() {
    let mut prefs = Prefs::default();
    prefs.set("online", false);
    let html = milktown::export::body(
        "# <u>Guide</u> [local](file:///guide.md) ![banner](https://example.invalid/banner.png)\n\n![cover](file:///cover.png)\n\n<a id=\"ref\" href=\"bad:value\">jump</a>",
        &prefs,
        None,
        false,
    );
    assert!(html.contains("<u>Guide</u> <a>local</a>"), "{html}");
    assert!(html.contains("alt=\"cover\""), "{html}");
    assert!(html.contains("<a id=\"ref\">jump</a>"), "{html}");
    for blocked in ["file:", "bad:", "https:"] {
        assert!(!html.contains(blocked), "{html}");
    }
}

#[test]
fn programs_reject_relative_paths_bad_quotes_and_invalid_formats_before_launching() {
    let output = Path::new("book.out");
    for (kind, key, value, message) in [
        (
            "custom",
            "command",
            "bin/convert",
            "Set a custom export program in Preferences",
        ),
        (
            "custom",
            "commandArgs",
            "'missing",
            "Invalid quotes in arguments",
        ),
        (
            "markdown",
            "pandocExtra",
            "--metadata \"missing",
            "Invalid quotes in arguments",
        ),
        ("markdown", "markdownSpec", "", "Invalid Pandoc format"),
        (
            "pandoc",
            "pandocTarget",
            "html --output a",
            "Invalid Pandoc format",
        ),
    ] {
        let mut prefs = Prefs::default();
        prefs.set("command", "/bin/cat");
        prefs.set(key, value);
        let profile = profiles::templates().find(|t| t.kind == kind).unwrap();
        assert_eq!(
            profile.program(&prefs, "pandoc", None, output).unwrap_err(),
            message,
            "{key}"
        );
    }
}

#[test]
fn custom_arguments_expand_known_names_once_and_keep_unknown_placeholders() {
    let mut prefs = Prefs::default();
    prefs.set("command", "/bin/echo");
    prefs.set(
        "commandArgs",
        r#""${currentFileFullName}" ${unknown} "${outputPath}" 'cost ${USD'"#,
    );
    let profile = profiles::resolve(&prefs, "custom").unwrap();
    let command = profile
        .program(
            &prefs,
            "",
            Some(Path::new("draft ${outputPath}.md")),
            Path::new("新 文件.out"),
        )
        .unwrap();
    assert_eq!(
        command.get_args().collect::<Vec<_>>(),
        [
            "draft ${outputPath}.md",
            "${unknown}",
            "新 文件.out",
            "cost ${USD"
        ]
    );
}

#[test]
fn restored_profiles_ignore_invalid_or_duplicate_items_and_never_reuse_an_existing_id() {
    let mut prefs = Prefs::default();
    prefs.set(
        "exportList",
        r#"[
        {"id":"user1","kind":"pandoc","name":"Slides"},
        {"id":"user1","kind":"html","name":"Duplicate"},
        {"id":"user2","kind":"unknown","name":"Missing"},
        {"id":"pdf","kind":"pdf","name":"Replacement"},
        {"id":"user9","kind":"image","name":"  "}
    ]"#,
    );
    let id = profiles::rename_or_add(&mut prefs, None, "reveal", "Talk").unwrap();
    let entries = profiles::list(&prefs);
    assert_eq!(entries.len(), 6);
    assert_eq!(entries[0].title(&prefs), "PDF");
    assert_eq!(entries[4].title(&prefs), "Slides");
    assert_eq!(entries[5].title(&prefs), "Talk");
    assert_ne!(id, "user1");
    assert_eq!(prefs.scoped(&id).get("outputExtension"), "html");
    profiles::modify(&mut prefs, "user1", "down").unwrap();
    assert_eq!(profiles::list(&prefs)[4].id, id);
}

#[test]
fn save_dialog_extensions_follow_the_profile_and_selected_image_format() {
    let mut prefs = Prefs::default();
    for (kind, ext) in [
        ("image", "png"),
        ("wiki", "mediawiki"),
        ("markdown", "md"),
        ("latexpdf", "pdf"),
        ("docx", "docx"),
        ("html", "html"),
    ] {
        assert_eq!(profiles::resolve(&prefs, kind).unwrap().ext(&prefs), ext);
    }
    prefs.set("imageFormat", "JPEG");
    assert_eq!(
        profiles::resolve(&prefs, "image").unwrap().ext(&prefs),
        "jpg"
    );
}

#[test]
fn reference_documents_and_cover_paths_remain_single_arguments() {
    for (kind, key, arg, file) in [
        ("latexpdf", "pdfEngine", "--pdf-engine", "Custom TeX"),
        (
            "docx",
            "referenceDoc",
            "--reference-doc",
            "style reference.docx",
        ),
        ("epub", "epubCSS", "--css", "layout 1.css"),
        ("epub", "cover", "--epub-cover-image", "封面 2.png"),
    ] {
        let mut settings = Prefs::default();
        settings.set(key, file);
        let profile = profiles::resolve(&settings, kind).unwrap();
        let command = profile
            .program(&settings, "pandoc", None, Path::new("book"))
            .unwrap();
        let args = command.get_args().collect::<Vec<_>>();
        assert!(args.windows(2).any(|pair| pair == [arg, file]), "{args:?}");
    }
}

#[test]
fn pandoc_auto_raw_output_matches_the_format_and_preserves_unfinished_math() {
    let profile = profiles::templates().find(|t| t.kind == "pandoc").unwrap();
    let mut p = Prefs::default();
    for (target, marker) in [
        ("mediawiki", "__TOC__"),
        ("beamer", r"\tableofcontents"),
        ("gfm", "{=markdown}"),
        ("markdown_strict", "{=markdown}"),
        ("html5", r##"href="#section""##),
    ] {
        p.set("pandocTarget", target);
        let doc = profile.input("[toc]\n\n# 2026\n\n$$x^2$$\n\n$$\nnot closed".into(), &p);
        assert!(doc.contains(marker), "{target}: {doc}");
        assert!(doc.contains("$$x^2$$"), "{doc}");
        assert!(doc.ends_with("$$\nnot closed"), "{doc}");
    }
}

#[test]
fn consecutive_front_matter_blocks_are_omitted_before_rendering_callouts() {
    let mut md = "---\ntitle: article\n---\n---\nauthor: private\n---\n\n".to_owned();
    for label in ["TIP", "WARNING", "CAUTION", "IMPORTANT"] {
        md.push_str(&format!("> [!{label}]\n> Information\n\n"));
    }
    md.push_str("    plain < pre\n\nwww.example.invalid\n\n> # Quoted heading\n");
    let html = milktown::export::body(&md, &Prefs::default(), None, false);
    assert!(
        !html.contains("private") && !html.contains("article"),
        "{html}"
    );
    for label in ["Tip", "Warning", "Caution", "Important"] {
        assert!(html.contains(&format!(">{label}</p>")), "{html}");
    }
    assert!(html.contains("plain &lt; pre"));
    assert!(html.contains(r#"<h1 id="quoted-heading""#), "{html}");
    assert!(html.contains("href=\"https://www.example.invalid\""));
}

#[test]
fn inline_media_can_span_lines_without_losing_following_formatted_text() {
    let mut p = Prefs::default();
    p.set("online", false);
    let html = milktown::export::body(
        "看 <video src=\"demo.mp4\">说明\n字幕 <track src=\"demo.vtt\" kind=\"subtitles\"></video> 结束。\n\n听 <audio src=\"demo.m4a\">**备用**\n\n试听 <audio src=\"preview.wav\"/> 尾段",
        &p,
        None,
        false,
    );
    for fragment in [
        "data-mt-media=\"video\"",
        "data-mt-tracks=",
        "demo.mp4",
        "demo.vtt",
        "结束。",
        "demo.m4a",
        "preview.wav",
        "<strong>备用</strong>",
        "尾段",
    ] {
        assert!(html.contains(fragment), "{fragment} in {html}");
    }
}

#[test]
fn incomplete_html_images_stay_inert_and_do_not_consume_the_next_paragraph() {
    let html = milktown::export::body(
        "<div><img alt=\"alone\"><img src=\"broken\n\n下一段 www.\n\n<a href=\"line\tbreak\">text</a>",
        &Prefs::default(),
        None,
        false,
    );
    assert!(html.contains("&lt;img alt="), "{html}");
    assert!(html.contains("下一段 www."), "{html}");
    assert!(html.contains("<a>text</a>"), "{html}");
    assert!(!html.contains("<img") && !html.contains("href="), "{html}");
}

#[test]
fn pandoc_default_target_defers_to_output_extension_and_does_not_fill_in_blank_equations() {
    let profile = profiles::templates().find(|t| t.kind == "pandoc").unwrap();
    let mut p = Prefs::default();
    p.set("pandocTarget", "");
    let command = profile
        .program(&p, "pandoc", None, Path::new("稿件.rtf"))
        .unwrap();
    let args = command.get_args().collect::<Vec<_>>();
    assert!(!args.iter().any(|&arg| arg == "-t"));
    assert_eq!(args.last().unwrap().to_str(), Some("稿件.rtf"));
    let source = "Title\n\n$$\n$$\n\nTail";
    assert_eq!(profile.input(source.into(), &p), source);
}
