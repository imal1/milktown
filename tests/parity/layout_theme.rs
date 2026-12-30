use super::Harness;
use milktown::{settings::Prefs, table::Align, theme::Theme};

pub(super) fn exercise(h: &mut Harness, home: &std::path::Path) -> anyhow::Result<()> {
    let mut theme = Theme::new(&Prefs::default(), "GitHub");
    // The native view applies the local sheet before WebKit returns metrics.
    theme.apply_css(
        r#":root { --paper: #123; --ink: rgb(201, 215, 224); --primary-color: blue }
           body { background-color: var(--paper); color: var(--ink); font-family: sans-serif }
           #write { max-width: 720px; font-size: 20px; line-height: 32px }
           pre { background: black; font-family: monospace }
           code { background: gray }
           #typora-sidebar { background-color: grey }
           h1 { font-family: serif; font-size: 50px; color: white }
           .md-diagram-panel-preview { text-align: end }"#,
    );
    assert_eq!(
        (theme.fg, theme.bg, theme.accent),
        (0xc9d7e0, 0x112233, 0x0000ff)
    );
    assert_eq!((theme.size, theme.width, theme.leading), (20., 720., 1.6));
    assert_eq!(
        (theme.body.as_str(), theme.code.as_str()),
        (".SystemUIFont", "Menlo")
    );
    assert_eq!(
        (theme.title.as_str(), theme.head_color, theme.heading[0]),
        ("Georgia", 0xffffff, 2.5)
    );
    assert_eq!(
        (theme.block, theme.inline, theme.aside),
        (0, 0x808080, 0x808080)
    );
    assert_eq!(theme.diagram_align, Align::Right);
    theme.apply_css(
        "a{color:red!important} p{line-height:1.75} .md-diagram-panel-preview{text-align:start}",
    );
    assert_eq!(
        (theme.accent, theme.leading, theme.diagram_align),
        (0xff0000, 1.75, Align::Left)
    );
    theme.apply_css("a{color:invalid} .md-diagram-panel-preview{text-align:center}");
    assert_eq!(
        (theme.accent, theme.diagram_align),
        (0xff0000, Align::Center)
    );
    h.pass("native_theme_resolves_color_variables_font_aliases_spacing_and_diagram_direction");
    inspector(h);
    fonts(h, home)?;
    exports(h, home)?;
    numbering(h, home)?;
    interrupted_stylesheet(h, home)?;
    font_packages(h, home)
}

fn inspector(h: &mut Harness) {
    use milktown::layout::Picture;
    let text = "[TOC]\n\n# The Lake\n\n## First BAY\n\n==Notes==";
    h.key("cmd-a");
    h.text(text);
    h.act("set:font:Lato");
    h.act("set:fontSize:18");
    h.act("set:width:600");
    h.key("cmd-alt-i");
    h.act("inspect-rule");
    h.text(
        "#write{background:#132536;max-width:400px} #write p{font-size:23px;font-family:Georgia}
         #write h1{text-transform:lowercase;text-align:right}
         .md-toc-h1 .md-toc-inner{text-transform:uppercase}
         .md-toc-h2 .md-toc-inner{text-transform:lowercase}
         #write mark{color:#ffffff;background:#bb6622}",
    );
    h.key("enter");
    super::wait_for(h, "CSS preview", |ed| ed.theme.bg == 0x132536);
    h.apply(|ed, _, _| {
        assert!(ed.theme.dark);
        assert_eq!(
            (ed.theme.body.as_str(), ed.theme.size, ed.theme.width),
            ("Lato", 18., 600.)
        );
        let heading = ed.page.row_at(text.find("The").unwrap()).unwrap();
        assert_eq!(heading.projection.text, "the lake");
        let body = ed.page.row_at(text.find("Notes").unwrap()).unwrap();
        assert!(heading.rect.x > body.rect.x + 100.);
        assert_eq!(f32::from(body.line.font_size), 18.);
        let labels: Vec<_> = ed
            .page
            .art
            .iter()
            .filter_map(|a| {
                if let Picture::Inline(line) = &a.pic {
                    Some(line.text.as_ref())
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(labels, ["THE LAKE", "first bay"]);
        let css = ed.theme.css();
        assert!(css.contains("text-transform:lowercase") && css.contains("text-align:right"));
    });
    h.key("escape");
    h.apply(|ed, _, _| {
        assert!(!ed.theme.dark);
        let heading = ed.page.row_at(text.find("The").unwrap()).unwrap();
        assert_eq!(heading.projection.text, "The Lake");
    });
    h.act("set:font:");
    h.act("set:fontSize:0");
    h.act("set:width:0");
    assert_eq!(h.source(), text);
    h.pass("css_preview_keeps_writing_preferences_and_separates_toc_and_heading_case");
}

fn fonts(h: &mut Harness, home: &std::path::Path) -> anyhow::Result<()> {
    use milktown::mac;
    use std::fs;
    let dir = home.join("Themes");
    fs::create_dir(&dir)?;
    let face = mac::resources().join("vendor/type/PT Serif-400-normal.woff2");
    fs::copy(&face, dir.join("paper.woff2"))?;
    fs::copy(&face, home.join("outside.woff2"))?;
    fs::copy(&face, dir.join("other.bin"))?;
    for file in ["empty.woff", "empty.ttf", "empty.otf"] {
        fs::write(dir.join(file), [])?;
    }
    let info = mac::call("font-info", serde_json::json!({"path":face}));
    let uri = format!(
        "data:font/woff2;base64,{}",
        info["base64"].as_str().unwrap()
    );
    let css = dir.join("Paper.css");
    fs::write(&css, format!(
        "@font-face{{font-family:PaperFace;src:url('paper.woff2')}}
         @font-face{{font-family:Backup;src:url('{uri}')}}
         @font-face{{font-family:Unavailable;src:url('../outside.woff2'),url('other.bin'),url('empty.woff'),url('empty.ttf'),url('empty.otf'),url('\\\\[invalid-host]\\face.woff2')}}
         #write{{font-family:PaperFace}}"
    ))?;
    let original = h.source();
    for _ in 0..2 {
        h.act("theme:Paper");
        h.apply(|ed, _, _| {
            assert_eq!(ed.theme.body, "PT Serif");
            let sheet = ed.theme.css();
            assert!(sheet.contains(&format!("url({uri})")));
            assert!(sheet.contains(&format!("url('{uri}')")));
            assert_eq!(sheet.matches("data:font/").count(), 2);
            for name in ["outside.woff2", "other.bin", "empty.", "invalid-host"] {
                assert!(!sheet.contains(name));
            }
        });
        h.act("theme:GitHub");
    }
    assert_eq!(h.source(), original);
    fs::remove_dir_all(dir)?;
    fs::remove_file(home.join("outside.woff2"))?;
    h.pass("theme_reopens_with_a_local_font_and_embeds_only_valid_in_scope_faces");
    Ok(())
}

fn exports(h: &mut Harness, home: &std::path::Path) -> anyhow::Result<()> {
    let text = "# Notes\n\n## 手记\n\n- 第一章\n\n| day | place |\n|---|---|\n| 1 | 湖 |";
    h.key("cmd-a");
    h.text(text);
    h.act("set:openExport:false");
    h.act("set:revealExport:false");
    for (theme, expected) in [
        (
            "Newsprint",
            [
                "text-transform:uppercase",
                "border-bottom:1px solid #c3c1ba",
            ],
        ),
        ("Pixyll", ["font-weight:300", "font-weight:900"]),
        ("Whitey", ["h2::after", "text-align:justify"]),
    ] {
        h.act(&format!("theme:{theme}"));
        let file = home.join(format!("{theme}.html"));
        crate::parity::files_picker::pick(h, "export-html", &[&file]);
        super::wait_for(h, theme, |ed| {
            file.is_file() && !ed.disabled("export-again")
        });
        let html = std::fs::read_to_string(&file)?;
        for property in expected {
            assert!(html.contains(property), "{theme} missing {property}");
        }
        assert!(html.contains("手记") && html.contains("第一章") && html.contains("湖"));
        assert_eq!(h.source(), text);
    }
    h.act("theme:GitHub");
    h.pass("styled_html_carries_newsprint_rules_pixyll_weights_and_whitey_centered_divider");
    Ok(())
}

fn numbering(h: &mut Harness, home: &std::path::Path) -> anyhow::Result<()> {
    use gpui::EntityInputHandler;
    use milktown::layout::Picture;
    use std::fs;
    let dir = home.join("Themes");
    fs::create_dir(&dir)?;
    fs::write(
        dir.join("Index.css"),
        r#"
        #write {counter-reset:chapter}
        h2::before {counter-increment:chapter;content:'"' counter(chapter) '" '}
        #write blockquote {border:0;margin-left:0;padding-left:0}
        #write ul {list-style-type:none}
    "#,
    )?;
    let text = "## Lake\n\n- North\n  Shore\n\n> West\n\n## Park\n\nEnd";
    h.key("cmd-a");
    h.text(text);
    h.act("theme:Index");
    super::wait_for(h, "quoted heading labels", |ed| {
        !ed.theme.headers.is_empty()
    });
    let first = |h: &mut Harness| h.apply(|ed, _, _| ed.page.rows[0].projection.text.clone());
    assert_eq!(first(h), "\"1\" Lake");
    h.apply(|ed, w, cx| {
        assert!(
            !ed.page
                .art
                .iter()
                .any(|a| matches!(a.pic, Picture::Bullet { .. }))
        );
        let quote = ed.page.row_at(text.find("West").unwrap()).unwrap();
        assert_eq!(quote.rect.x, ed.page.first_x);
        ed.set_selected_text_range(1..1, w, cx);
    });
    h.draw();
    assert_eq!(first(h), "## Lake");
    h.apply(|ed, _, _| {
        let next = ed.page.row_at(text.find("Park").unwrap()).unwrap();
        assert_eq!(next.projection.text, "\"2\" Park");
    });
    h.act("goto:3");
    assert_eq!(first(h), "\"1\" Lake");
    let indent = text.find("  Shore").unwrap() + 1;
    h.apply(|ed, w, cx| ed.set_selected_text_range(indent..indent, w, cx));
    h.draw();
    let continuation = |h: &mut Harness| {
        h.apply(|ed, _, _| {
            ed.page
                .row_at(text.find("Shore").unwrap())
                .unwrap()
                .projection
                .text
                .clone()
        })
    };
    assert_eq!(continuation(h), "  Shore");
    h.key("right");
    assert_eq!(continuation(h), "Shore");
    h.text("Sea");
    assert_eq!(h.source(), text.replace("Shore", "SeaShore"));
    h.key("cmd-z");
    h.act("theme:GitHub");
    fs::remove_dir_all(dir)?;
    assert_eq!(h.source(), text);
    h.pass("heading_labels_survive_editing_the_marker_and_continuation_indent");
    Ok(())
}

fn interrupted_stylesheet(h: &mut Harness, home: &std::path::Path) -> anyhow::Result<()> {
    use std::fs;
    let dir = home.join("Themes");
    fs::create_dir(&dir)?;
    fs::write(home.join("escape.css"), "#write{background:#003355}")?;
    let p = Prefs::default();
    assert!(Theme::new(&p, "../escape").custom_css.is_empty());
    let sheet = dir.join("Draft.css");
    for tail in [
        "@import 'pending.css'",
        "@font-face {font-family:Draft;src:url(",
        "@font-face {font-family:Draft;src:url(}",
    ] {
        fs::write(&sheet, format!("#write{{color:#214b70}} {tail}"))?;
        let mut theme = Theme::new(&p, "Draft");
        assert_eq!(theme.fg, 0x214b70);
        let initial = theme.clone();
        theme.apply_css(
            "#write{color:var(--unfinished);background:var(--pending);width:calc(;font-size:?}
             pre{background:var(--block)} code{background:???}
             #typora-sidebar{background:rgb(22,33)}
             h1{color:var(--head);font-size:bad}",
        );
        assert_eq!(theme.bg, initial.bg);
        assert_eq!(theme.width, initial.width);
        assert_eq!(theme.size, initial.size);
        assert_eq!(theme.block, initial.block);
        assert_eq!(theme.inline, initial.inline);
        assert_eq!(theme.aside, initial.aside);
        assert_eq!(theme.head_color, initial.head_color);
        assert_eq!(theme.heading, initial.heading);
        assert!(!theme.measured(&serde_json::Value::Null, &p));
        assert_eq!(theme.fg, 0x214b70);
    }
    fs::remove_dir_all(dir)?;
    fs::remove_file(home.join("escape.css"))?;
    // A partial measurement can update width without losing the installed fonts or list styles.
    let mut night = Theme::new(&p, "Night");
    let before = night.clone();
    assert!(night.measured(&serde_json::json!({"#write": {"max-width": 560}}), &p));
    assert_eq!(night.width, 560.);
    assert_eq!(night.body, before.body);
    assert_eq!(night.code, before.code);
    assert_eq!(night.bullets, before.bullets);
    assert_eq!(night.ordered, before.ordered);
    assert_eq!(night.diagram_align, before.diagram_align);
    assert_eq!(night.table().normal, before.bg);
    h.pass("incomplete_stylesheets_preserve_last_valid_colors_sizes_and_import_scope");
    Ok(())
}

fn font_packages(h: &mut Harness, home: &std::path::Path) -> anyhow::Result<()> {
    use std::{env, fs, process::Command};
    for package in ["missing", "damaged"] {
        let root = home.join(format!("fonts-{package}"));
        fs::create_dir(&root)?;
        if package == "damaged" {
            let fonts = root.join("vendor/type");
            fs::create_dir_all(&fonts)?;
            fs::write(fonts.join("body.woff2"), b"wOF2")?;
        }
        let result = Command::new(env::current_exe()?)
            .arg("--layout-fonts")
            .env("MILKTOWN_RESOURCES", &root)
            .env("TMPDIR", &root)
            .env("BB_THREAD_STORAGE", &root)
            .output()?;
        anyhow::ensure!(
            result.status.success(),
            "{package} fonts: {}",
            String::from_utf8_lossy(&result.stderr)
        );
    }
    h.pass("missing_and_damaged_font_packages_keep_chinese_text_selectable_and_editable");
    Ok(())
}
