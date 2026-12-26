//! Exercises the exact browser, compression and bitmap paths used by the app.
use milktown2::{export, mac, settings::Prefs, theme::Theme};
use serde_json::{Value, json};
use std::{
    fs,
    path::PathBuf,
    time::{Duration, Instant},
};
fn run(op: &str, args: Value) -> (u64, Value) {
    let id = mac::start(None, op, args);
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(34) {
        mac::call("pump", json!({"seconds":0.02}));
        if let Some(v) = mac::take(id) {
            return (id, v);
        }
    }
    (id, json!({"error":"timed out in test"}))
}
fn main() -> anyhow::Result<()> {
    let dir = PathBuf::from(std::env::args().nth(1).unwrap_or("target/exports".into()));
    fs::create_dir_all(&dir)?;
    mac::call("initialize", json!({}));
    let mut p = Prefs::default();
    p.set("online", false);
    p.set("header", "Milktown 2  ${title}");
    let t = Theme::from_prefs(&p, false);
    let mut failures = 0;
    let mut results = vec![];
    let mut record = |name: &str, pass: bool, value: Value| {
        eprintln!(
            "{} {}  {}",
            if pass { "ok" } else { "FAIL" },
            name,
            value.to_string().chars().take(780).collect::<String>()
        );
        results.push(json!({"name":name,"status":if pass{"passed"}else{"failed"},"result":value}));
        failures += usize::from(!pass)
    };
    let mut custom = t.clone();
    custom.custom_css = String::from(
        ":root{--ink:#104074;--paper:#eee8df;--font:20px} #write{color:var(--ink);background:var(--paper);font-size:var(--font);line-height:1.75;max-width:calc(30em + 15px)} #write h2{font-size:1.8em;font-weight:400;border-bottom:3px solid green;text-align:center;text-transform:uppercase;font-style:italic} #write blockquote {margin-left:12px;padding-left:14px;border-left:3px solid #cc9900;font-style:italic} #typora-sidebar{background:#e9dadd} #write .md-diagram-panel-preview{text-align:right}",
    );
    let (_, styles) = run("css", custom.measure_request(&p, 1000.));
    let measured = custom.measured(&styles, &p);
    let ok = measured
        && custom.fg == 0x104074
        && custom.bg == 0xeee8df
        && custom.aside == 0xe9dadd
        && custom.diagram_align == milktown2::table::Align::Right
        && custom.size == 20.
        && custom.leading == 1.75
        && custom.width == 615.
        && custom.heading[1] == 1.8
        && !custom.headers[1].bold
        && custom.headers[1].rule == 3.
        && custom.headers[1].align == milktown2::table::Align::Center
        && custom.headers[1].italic
        && custom.headers[1].case == milktown2::markdown::LetterCase::Upper
        && custom.quote_style.left == 12.
        && custom.quote_style.pad == 14.
        && custom.quote_style.border == 3.
        && custom.quote_style.color == 0xcc9900
        && custom.quote_style.italic;
    record(
        "theme-css-metrics",
        ok,
        json!({"size":custom.size,"leading":custom.leading,"width":custom.width,"heading":custom.heading[1],"actual":styles["h2"]}),
    );
    let gothic = Theme::new(&p, "Gothic");
    let dest = dir.join("gothic.html");
    let args = export::make_request(
        include_str!("../fixtures/type.md"),
        &p,
        &gothic,
        None,
        Some(&dest),
        "html",
        "Gothic",
    );
    let (_, v) = run("export", args);
    let result = fs::read_to_string(dest).unwrap_or_default();
    let embedded = result.matches("data:font/otf;base64,T1RUTw").count();
    record(
        "gothic-html-embeds-original-fonts",
        v["error"].is_null()
            && embedded == 4
            && result.contains("text-transform:uppercase")
            && result.contains("text-align:center"),
        json!({"fonts":embedded,"bytes":result.len(),"export":v}),
    );
    let tokens = mac::call(
        "highlight",
        json!({"lang":"rust","text":"fn main() { let x = 42; }"}),
    );
    record(
        "highlight",
        tokens.as_str().is_some_and(|a| {
            a.len() == "fn main() { let x = 42; }".len() && a.starts_with("11") && a.contains("33")
        }),
        tokens,
    );
    let (_, v) = run(
        "paste-html",
        json!({"content":"<body><h3>标记</h3><p><strong>Text</strong> <a href='https://example.org/'>Link</a></p></body>"}),
    );
    record(
        "paste-html",
        v["text"]
            .as_str()
            .is_some_and(|s| s.contains("### 标记") && s.contains("**Text**")),
        v,
    );
    for (name, kind, src) in [
        (
            "html",
            "html",
            "<div style='color: #c04030; font-size: 24px'><b>中文内容</b> Hello World !</div>",
        ),
        ("inline", "inline", r"E=mc^2"),
        (
            "math",
            "math",
            r"\int_{-\infty}^\infty e^{-x^2}\,\mathrm{d}x = \sqrt{\pi}",
        ),
        (
            "symbols",
            "math",
            r"\mathbb{Q}\subset\mathfrak{C} \quad \ce{2H2 + O2 -> 2H2O} \quad \oiint\limits_S",
        ),
        (
            "mermaid",
            "mermaid",
            "flowchart LR\nA[笔记]-->B{校对}\nB-->C[发布]",
        ),
        ("sequence", "sequence", "Alice->Bob: Hello\nBob-->Alice: Hi"),
        (
            "flow",
            "flow",
            "st=>start: Start\ne=>end: End\nop=>operation: Review\nst->op->e",
        ),
        ("zenuml", "mermaid", "zenuml\n  Alice->Bob: Hello"),
    ] {
        if name != "html" {
            let format = match name {
                "inline" => "png",
                "symbols" => "jpg",
                _ => "svg",
            };
            let path = dir.join(format!("figure-{name}.{format}"));
            let args = export::figure_request(src, kind, &t, &path, format);
            let (_, v) = run("figure", args);
            let valid = if format == "svg" {
                let svg = fs::read_to_string(&path).unwrap_or_default();
                svg.starts_with("<svg")
                    && svg.contains("xmlns=\"http://www.w3.org/2000/svg\"")
                    && svg.len() > 300
                    && !svg.contains("<script")
                    && !svg.contains("milktown://")
            } else {
                image::open(&path).is_ok_and(|decoded| {
                    decoded.width() > 15
                        && decoded.height() > 6
                        && decoded
                            .to_rgb8()
                            .pixels()
                            .any(|p| p.0.iter().any(|&c| c < 140))
                })
            };
            record(
                &format!("save-{name}-{format}"),
                valid && v["error"].is_null(),
                v,
            );
        }
        let (id, mut v) = run(
            "render",
            json!({"source":src,"kind":kind,"width":700,"fg":"#222222","bg":"#ffffff","css":t.css(),"dark":false,"size":16}),
        );
        let mut ink = 0;
        if let Some(img) = mac::bitmap(id, "", 0, 0) {
            let mut bytes = img.as_bytes(0).unwrap().to_vec();
            for c in bytes.as_chunks_mut::<4>().0 {
                c.swap(0, 2);
                if c[3] > 20 && c[..3].iter().any(|a| *a < 214) {
                    ink += 1
                }
            }
            let sz = img.size(0);
            image::RgbaImage::from_raw(sz.width.0 as u32, sz.height.0 as u32, bytes)
                .unwrap()
                .save(dir.join(format!("{name}.png")))?;
        }
        v["pixels"] = json!(ink);
        record(name, ink > 10, v);
    }
    let (_, v) = run(
        "render",
        json!({"kind":"mathml","source":r"\frac{a}{x^2}","width":720,"display":true,"size":16}),
    );
    record(
        "tex-to-mathml",
        v["mathml"]
            .as_str()
            .is_some_and(|s| s.contains("<mfrac") && s.contains("<msup")),
        v,
    );
    for (label, source, physics, needle) in [
        (
            "physics-package",
            r"\dv{f}{x} + \bra{\phi}\ket{\psi}",
            true,
            "<mfrac",
        ),
        (
            "local-macro",
            r"\newcommand{\milktown}[1]{\sqrt{#1}}\milktown{2}",
            false,
            "<msqrt",
        ),
        (
            "macro-isolation",
            r"\newcommand{\milktown}[1]{\frac{1}{#1}}\milktown{3}",
            false,
            "<mfrac",
        ),
    ] {
        let (_, v) = run(
            "render",
            json!({"kind":"mathml","source":source,"width":720,"display":true,"physics":physics,"size":16}),
        );
        record(
            label,
            v["mathml"]
                .as_str()
                .is_some_and(|s| s.contains(needle) && !s.contains("merror")),
            v,
        );
    }
    let media_path = dir.join("multimedia.html");
    let content = r##"<video controls poster="still.png"><source src="movies/sample.mp4" type="video/mp4"></video>

<audio src="sound.wav" />

<iframe title="Linked site" src="https://example.org/"></iframe>

<video src="javascript:bad()" onclick="harm()"></video>

<div>
  <b>Test HTML block</b>
  <script>bad()</script>
</div>
"##;
    let args = export::make_request(content, &p, &t, None, Some(&media_path), "html", "Media");
    let (_, v) = run("export", args);
    let serialized = fs::read_to_string(&media_path).unwrap_or_default();
    record(
        "export-safe-multimedia",
        v["error"].is_null()
            && serialized.contains("<video controls")
            && serialized.contains("movies/sample.mp4")
            && serialized.contains("<audio controls")
            && serialized.contains("<b>Test HTML block</b>")
            && !serialized.contains("javascript:")
            && !serialized.contains("onclick")
            && !serialized.contains("<script"),
        v,
    );
    let media_dir = dir.join("local-clips");
    fs::create_dir_all(media_dir.join("tracks")).unwrap();
    for path in ["movie.mp4", "poster.jpg", "tracks/试 用.vtt"] {
        fs::write(media_dir.join(path), []).unwrap()
    }
    let document = media_dir.join("captions.md");
    let dest = dir.join("movie.html");
    let markdown = r#"<video poster="poster.jpg">
<source src="movie.mp4" type="video/mp4">
<track kind="subtitles" srclang="zh" label="甲 &amp; 乙" src="tracks/试%20用.vtt" default>
<track label="invisible" src="javascript:alert(0)" onload="bad()">
</video>"#;
    let args = export::make_request(
        markdown,
        &p,
        &t,
        Some(&document),
        Some(&dest),
        "html",
        "Subtitles",
    );
    let (_, v) = run("export", args);
    let html = fs::read_to_string(dest).unwrap_or_default();
    record(
        "export-video-relative-track-poster-and-unsafe-url",
        v["error"].is_null()
            && html.contains("<video controls")
            && html.contains("src=\"local-clips/movie.mp4\"")
            && html.contains("poster=\"local-clips/poster.jpg\"")
            && html.contains("<track kind=\"subtitles\"")
            && html.contains("src=\"local-clips/tracks/试%20用.vtt\"")
            && html.contains("srclang=\"zh\"")
            && html.contains("label=\"甲 &amp; 乙\"")
            && html.contains("default=\"\"")
            && !html.contains("javascript:")
            && !html.contains("invisible")
            && !html.contains("data-mt-track"),
        v,
    );
    let md = include_str!("../fixtures/metadata.md");
    let mut custom = p.clone();
    custom.set("appendHead", r#"<meta name="site" content="Milktown">"#);
    custom.set("appendBody", "<p>Default footer</p>");
    let yaml = dir.join("metadata.html");
    let off = export::make_request(md, &custom, &t, None, Some(&yaml), "html", "Title");
    let (_, v) = run("export", off);
    let serialized = fs::read_to_string(&yaml).unwrap_or_default();
    record(
        "yaml-off-preserves-global-export-settings",
        v["error"].is_null()
            && serialized.contains("<title>Title</title>")
            && serialized.contains("Default footer")
            && !serialized.contains("<details")
            && !serialized.contains("第 2 期")
            && !serialized.contains("typora-append-")
            && !serialized.contains("Evening light"),
        v,
    );
    custom.set("exportYaml", true);
    let enhanced = export::make_request(md, &custom, &t, None, Some(&yaml), "html", "Title");
    let (_, v) = run("export", enhanced);
    let serialized = fs::read_to_string(&yaml).unwrap_or_default();
    record(
        "yaml-template-metadata-outline-and-repeated-heading-anchors",
        v["error"].is_null()
            && serialized.contains("<title>河岸与渡口</title>")
            && serialized.contains("<details id=\"mt-outline\" open")
            && serialized.contains("id=\"outline-content\"")
            && serialized.contains("class=\"outline-h1\"")
            && serialized.contains("class=\"outline-item\"")
            && serialized.contains("class=\"outline-label\"")
            && serialized.contains("<a href=\"#%E6%B2%B3%E9%9D%A2-1\"")
            && serialized.contains("name=\"site\" content=\"Milktown\"")
            && serialized.contains("name=\"description\" content=\"Evening light over the water\"")
            && serialized.contains("name=\"edition\" content=\"第 2 期 &amp; &quot;秋&quot;\"")
            && serialized.contains("footer { color: #31605a }")
            && serialized.contains("<footer>第 2 期 &amp; \"秋\" · River, May, 叶子</footer>")
            && !serialized.contains("Default footer")
            && !serialized.contains("typora-append-"),
        v,
    );
    let pdf = dir.join("metadata.pdf");
    let args = export::make_request(md, &custom, &t, None, Some(&pdf), "pdf", "Title");
    let (_, v) = run("export", args);
    record(
        "pdf-yaml-template",
        v["error"].is_null() && pdf.is_file(),
        v,
    );
    let plain = dir.join("plain-template.html");
    let injection = md
        .replace("Evening light", "& <i>Not a tag</i>")
        .replace(
            "<style>",
            r#"<meta http-equiv="refresh" content="0"><script>window.bad=1</script><style>"#,
        )
        .replace(
            "<footer>",
            r#"<script>window.bad=1</script><footer onclick="bad()">"#,
        );
    let args = export::make_request(
        &injection,
        &custom,
        &t,
        None,
        Some(&plain),
        "plain",
        "Title",
    );
    let (_, v) = run("export", args);
    let serialized = fs::read_to_string(&plain).unwrap_or_default();
    record(
        "export-templates-are-inert-and-plain-html-skips-sidebar",
        v["error"].is_null()
            && !serialized.contains("http-equiv")
            && !serialized.contains("onclick")
            && !serialized.contains("<style")
            && !serialized.contains("<script")
            && !serialized.contains("<details")
            && !serialized.contains("<i>Not")
            && serialized.contains("<footer>"),
        v,
    );
    let variable_html = dir.join("publisher.html");
    let mut publishing = p.clone();
    publishing.set("exportYaml", true);
    publishing.set("appendBody","<footer>${currentFileName} / ${currentFileFullName} / ${outputFileName} / ${outputFileFullName} / ${book.edition.name} / ${today}</footer>");
    let args = export::make_request(
        "---\nbook:\n  edition:\n    name: Final & Approved\ncurrentFileName: Override\noutputFileName: Invalid\n---\n正文",
        &publishing,
        &t,
        Some(&dir.join("notes.2026.md")),
        Some(&variable_html),
        "html",
        "Draft",
    );
    let date = args["variables"]["today"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    let (_, v) = run("export", args);
    record("export-filename-variables-and-nested-yaml",v["error"].is_null()&&date.len()==10&&fs::read_to_string(&variable_html)?.contains(&format!("notes.2026 / notes.2026.md / publisher / publisher.html / Final &amp; Approved / {date}")),v);
    let mut diagram = p.clone();
    diagram.set("diagramAlign", "left");
    diagram.set("sequenceStyle", "hand");
    diagram.set("mermaidTheme", "forest");
    diagram.set("mermaidNumbers", true);
    diagram.set("mermaidCurve", "basis");
    let diagram_path = dir.join("diagram-preferences.html");
    let chart = Theme::from_prefs(&diagram, false);
    let doc = "```mermaid\nsequenceDiagram\n    A->>B: Test\n    B-->>A: OK\n```\n\n```mermaid\ngraph LR\n a[Test] --> b[Diagram]\n a --> c[Done]\n```\n\n```sequence\nAlice->Bob: Hello\n```\n";
    let (_, v) = run(
        "export",
        export::make_request(
            doc,
            &diagram,
            &chart,
            None,
            Some(&diagram_path),
            "html",
            "Diagrams",
        ),
    );
    let html = fs::read_to_string(diagram_path).unwrap_or_default();
    record(
        "diagram-settings-through-export",
        v["error"].is_null()
            && v["warning"].as_str() == Some("")
            && chart.diagram_align == milktown2::table::Align::Left
            && html.contains("md-diagram-panel-preview{text-align:left}")
            && html.matches("<svg").count() >= 3
            && html.contains("sequenceNumber")
            && html.to_ascii_lowercase().contains("#cde498"),
        v,
    );
    diagram.set("math", true);
    diagram.set("latexDelimiters", true);
    let output = dir.join("latex-delimiters.html");
    let (_, v) = run(
        "export",
        export::make_request(
            include_str!("../fixtures/latex.md"),
            &diagram,
            &chart,
            None,
            Some(&output),
            "html",
            "LaTeX",
        ),
    );
    let html = fs::read_to_string(output).unwrap_or_default();
    record(
        "latex-delimiters-inline-display-code-and-escape",
        v["error"].is_null()
            && v["warning"].as_str() == Some("")
            && html.matches("<svg").count() >= 11
            && html.contains(r"<code>\(x \ne 0\)</code>")
            && !html.contains("MTexpr"),
        v,
    );
    for style in ["SVG", "TeX", "MathML"] {
        diagram.set("mathHTML", style);
        let dest = dir.join(format!("plain-{style}.html"));
        let (_, v) = run(
            "export",
            export::make_request(
                "Text $x^2$\\(y^3\\)\n\n$$\ny + 1\n$$\n\n\\[x - 2\\]",
                &diagram,
                &chart,
                None,
                Some(&dest),
                "plain",
                "Math",
            ),
        );
        let html = fs::read_to_string(dest).unwrap_or_default();
        let valid = match style {
            "TeX" => {
                html.contains(r"\(x^2\)")
                    && html.contains(r"\(y^3\)")
                    && html.contains("x - 2")
                    && html.contains(r"\[")
                    && html.contains(r"\]")
                    && !html.contains("<svg")
            }
            "MathML" => {
                html.matches("<math ").count() == 4
                    && html.contains("<msup ")
                    && html.contains("display=\"block\"")
                    && !html.contains("<svg")
            }
            _ => html.matches("<svg").count() == 4,
        };
        record(
            &format!("plain-html-formula-{style}"),
            v["error"].is_null()
                && v["warning"].as_str() == Some("")
                && valid
                && !html.contains("<style>"),
            v,
        );
    }
    let math_path = dir.join("equation-numbers.html");
    let mut numbered = p.clone();
    numbered.set("mathNumber", "All");
    let args = export::make_request(
        include_str!("../fixtures/math.md"),
        &numbered,
        &t,
        None,
        Some(&math_path),
        "html",
        "Equations",
    );
    let (_, v) = run("export", args);
    let serialized = fs::read_to_string(&math_path).unwrap_or_default();
    record(
        "equation-numbering-and-refs",
        v["error"].is_null()
            && v["warning"].as_str() == Some("")
            && serialized.matches("<mjx-container").count() >= 7
            && !serialized.contains("\\ref{custom}"),
        v,
    );
    let physics_path = dir.join("physics.html");
    numbered.set("physics", true);
    numbered.set("math", true);
    let args = export::make_request(
        include_str!("../fixtures/physics.md"),
        &numbered,
        &t,
        None,
        Some(&physics_path),
        "html",
        "Physics",
    );
    let (_, v) = run("export", args);
    let serialized = fs::read_to_string(&physics_path).unwrap_or_default();
    record(
        "export-physics-macros-and-references",
        v["error"].is_null()
            && v["warning"].as_str() == Some("")
            && serialized.matches("<mjx-container").count() >= 5
            && !serialized.contains(r"\eqref{matrix}")
            && !serialized.contains("data-mjx-error"),
        v,
    );
    let mut print_test = p.clone();
    print_test.set("marginType", "Custom");
    print_test.set("marginLeft", 40);
    print_test.set("marginRight", 15);
    print_test.set("marginTop", 16);
    print_test.set("marginBottom", 30);
    print_test.set("page", "A4");
    print_test.set("landscape", true);
    print_test.set("pdfBreak", true);
    print_test.set("header", "North");
    print_test.set("footer", "South ${outputFileName} ${totalPages}");
    let spread = dir.join("spread.pdf");
    let sample = "# NorthSea\n\n[AnchorLabel](https://example.org/left)\n\n# SouthSea\n\n[AnchorEnd](https://example.org/end)";
    let args = export::make_request(sample, &print_test, &t, None, Some(&spread), "pdf", "Proof");
    let (_, v) = run("export", args);
    record(
        "pdf-asymmetric-margins-landscape",
        v["error"].is_null() && spread.is_file(),
        v,
    );
    print_test.set("imageWidth", 460);
    print_test.set("imageQuality", "Medium");
    print_test.set("imageFormat", "PNG");
    let poster = dir.join("poster.png");
    let mut pixel_heights = vec![];
    for size in [14, 36] {
        print_test.set("imageFont", size);
        let args = export::make_request(
            "The sun rose above the harbour.\n\n新的一天从清晨的码头开始。",
            &print_test,
            &t,
            None,
            Some(&poster),
            "image",
            "Poster",
        );
        let (_, v) = run("export", args);
        let (width, height) = image::image_dimensions(&poster)?;
        pixel_heights.push(height);
        record(
            &format!("image-medium-width-{size}"),
            width == 460 && v["error"].is_null(),
            json!({"width":width,"height":height}),
        );
    }
    record(
        "image-font-size",
        pixel_heights[1] > pixel_heights[0],
        json!(pixel_heights),
    );
    let mut pagination = p.clone();
    pagination.set("pdfBreak", true);
    pagination.set("exportYaml", true);
    pagination.set("page", "Custom");
    pagination.set("paperSize", "148 × 210");
    let mut book = include_str!("../fixtures/pagination.md").to_owned();
    for i in 0..160 {
        book.push_str(&format!("Run{i:03}\\\n"))
    }
    let paged = dir.join("pagination.pdf");
    let args = export::make_request(
        &book,
        &pagination,
        &t,
        None,
        Some(&paged),
        "pdf",
        "Untitled",
    );
    let (_, v) = run("export", args);
    record(
        "pdf-header-breaks-links",
        v["error"].is_null() && paged.metadata().is_ok_and(|m| m.len() > 1000),
        v,
    );
    let sample = fs::read_to_string("fixtures/special.md")?
        + &fs::read_to_string("fixtures/writing.md")?.repeat(2);
    for (kind, suffix) in [
        ("html", "html"),
        ("plain", "html"),
        ("pdf", "pdf"),
        ("image", "png"),
        ("image", "jpg"),
    ] {
        let path = dir.join(format!("test-{kind}.{suffix}"));
        if suffix == "jpg" {
            p.set("imageFormat", "JPEG")
        }
        let args = export::make_request(&sample, &p, &t, None, Some(&path), kind, "测试文档");
        let (_, mut v) = run("export", args);
        let size = path.metadata().map(|m| m.len()).unwrap_or_default();
        v["bytes"] = json!(size);
        let mut full = true;
        if kind == "image" {
            let image = image::open(&path)?.to_rgb8();
            let last = image
                .rows()
                .skip((image.height() as usize * 2) / 3)
                .flatten()
                .filter(|pixel| pixel.0.iter().any(|&n| n < 140))
                .count();
            v["lowerThirdInk"] = json!(last);
            full = last > 500;
        }
        record(
            &format!("export-{kind}-{suffix}"),
            full && size > 3000
                && v["error"].is_null()
                && v["warning"].as_str().unwrap_or_default().is_empty(),
            v,
        )
    }
    fs::write(
        dir.join("offline.json"),
        serde_json::to_vec_pretty(&results)?,
    )?;
    anyhow::ensure!(failures == 0, "{failures} offline test failures");
    Ok(())
}
