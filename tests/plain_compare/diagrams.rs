use super::*;
use milktown::{
    layout::{Page, Picture},
    paint::Rect,
};

fn bitmaps(page: &Page) -> impl Iterator<Item = Rect> + '_ {
    page.art
        .iter()
        .filter(|art| matches!(art.pic, Picture::Bitmap(_)))
        .map(|art| art.rect)
}

fn frame(h: &mut Harness) {
    h.apply(|ed, w, cx| ed.tick(w, cx));
    mac::call("pump", json!({"seconds":0.01}));
    h.draw();
}

fn wait_for(h: &mut Harness, what: &str, ready: impl Fn(&Page) -> bool) {
    let until = Instant::now() + Duration::from_secs(10);
    while !h.apply(|ed, _, _| {
        let page = ed.plain_pages().map_or(&ed.page, |(pane, _)| &pane.page);
        ready(page)
    }) {
        assert!(Instant::now() < until, "waiting for {what}");
        frame(h);
    }
}

// Inspect the interior of each on-screen bitmap, excluding the header rule.
fn painted(h: &mut Harness) -> anyhow::Result<Vec<Rect>> {
    let (images, scale) = h.apply(|ed, w, _| {
        let (preview, _) = ed.plain_pages().unwrap();
        let images = bitmaps(&preview.page)
            .map(|r| preview.screen(r))
            .collect::<Vec<_>>();
        (images, w.scale_factor())
    });
    let shot = h.cx.capture_screenshot(h.win.into())?;
    for image in &images {
        let r = image.inset(4.);
        let area = image::imageops::crop_imm(
            &shot,
            (r.x * scale) as u32,
            (r.y * scale) as u32,
            (r.w * scale) as u32,
            (r.h * scale) as u32,
        )
        .to_image();
        let green = area.get_pixel(0, 0).0[1];
        assert!(
            area.pixels().any(|p| p.0[1].abs_diff(green) > 35),
            "blank bitmap at {image:?}"
        );
    }
    Ok(images)
}

fn check_source(page: &Page, text: &str) {
    let lines = page.rows.iter().map(|r| r.projection.text.as_str());
    assert!(lines.eq(text.split('\n')), "Markdown changed");
}

pub(super) fn run(h: &mut Harness) -> anyhow::Result<()> {
    let formula = r"$$\frac{1}{x^2+1}$$";
    let text = format!("导言\n\n{formula}\n\n{}", "下文\n\n".repeat(30));
    open(h, Start::Text(text.clone()))?;
    h.key("cmd-alt-/");
    let y = h.apply(|ed, _, _| {
        let (preview, _) = ed.plain_pages().unwrap();
        let row = preview.page.rows.iter().find(|r| r.logical == 2).unwrap();
        assert_eq!(row.projection.text, formula);
        preview.screen(row.rect).y
    });
    scroll(h, 210., 250., y - 28.);
    wait_for(h, "display formula", |page| bitmaps(page).next().is_some());
    assert_eq!(painted(h)?.len(), 1);
    h.apply(|ed, _, _| {
        let (preview, source) = ed.plain_pages().unwrap();
        let image = preview.screen(bitmaps(&preview.page).next().unwrap());
        assert!((image.y - 28.).abs() < 0.1, "formula at {image:?}");
        let row = &source.page.rows[2];
        assert_eq!(row.projection.text, formula);
        assert!((source.screen(row.rect).y - image.y).abs() < 0.1);
    });
    h.key("escape");
    assert_eq!(h.source(), text);
    h.pass("plain_compare_keeps_display_formula_at_the_top_when_typeset");

    let diagram = format!(
        "```mermaid\nflowchart TD\n{}    A --> B --> C --> D\n```",
        (1..=56)
            .map(|n| format!("    %% 校对 {n}  \n"))
            .collect::<String>()
    );
    assert_eq!(diagram.lines().count(), 60);
    let text = format!(
        "导言\n\n$$\nx^2 + y^2 = 1\n$$\n\n{diagram}\n图后正文\n\n{}",
        "继续\n\n".repeat(24)
    );
    open(h, Start::Text(text.clone()))?;
    h.key("cmd-alt-/");
    // The visible code in the preview is replaced by a much shorter diagram.
    let middle = text.find("    %% 校对 30").unwrap();
    let y = h.apply(|ed, _, _| {
        let (preview, _) = ed.plain_pages().unwrap();
        let row = preview.page.row_at(middle).unwrap();
        assert_eq!(row.projection.text, "    %% 校对 30  ");
        preview.screen(row.rect).y
    });
    scroll(h, 210., 250., y - 28.);
    resize(h, 1180.);
    wait_for(h, "MathJax and Mermaid", |page| bitmaps(page).count() == 2);
    let check_line = |h: &mut Harness| {
        h.apply(|ed, _, _| {
            let (preview, source) = ed.plain_pages().unwrap();
            assert!(
                !preview
                    .page
                    .rows
                    .iter()
                    .any(|row| (2..66).contains(&row.logical))
            );
            check_source(&source.page, &text);
            let row = source.page.row_at(middle).unwrap();
            assert_eq!(row.projection.text, "    %% 校对 30  ");
            let y = source.screen(row.rect).y;
            assert!((y - 28.).abs() < 0.1, "diagram source at {y}");
        })
    };
    check_line(h);
    resize(h, 680.);
    wait_for(h, "stacked diagram", |page| bitmaps(page).count() == 2);
    check_line(h);
    resize(h, 960.);
    wait_for(h, "resized diagram", |page| bitmaps(page).count() == 2);
    check_line(h);
    scroll(h, 730., 250., -100_000.);
    assert_eq!(painted(h)?.len(), 2);
    let next = text.find("图后正文").unwrap();
    let next_y = |h: &mut Harness| {
        h.apply(|ed, _, _| {
            let (preview, source) = ed.plain_pages().unwrap();
            let image = preview.screen(bitmaps(&preview.page).nth(1).unwrap());
            let start = source.screen(source.page.caret(text.find("```mermaid").unwrap()));
            assert!((image.y - start.y).abs() < 0.1);
            assert!((250. ..450.).contains(&image.h), "diagram {image:?}");
            let end = source.screen(source.page.caret(next - 1));
            assert!(end.bottom() - image.bottom() > preview.area.h);
            let a = preview.screen(preview.page.caret(next));
            let b = source.screen(source.page.caret(next));
            assert!((a.y - b.y).abs() < 0.1 && a.y >= end.bottom());
            a.y
        })
    };
    let y = next_y(h);
    scroll(h, 210., 250., y - 240.);
    assert!((next_y(h) - 240.).abs() < 0.1);
    scroll(h, 730., 250., -160.);
    assert!((next_y(h) - 400.).abs() < 0.1);
    h.key("escape");
    assert_eq!(h.source(), text);
    h.pass("plain_compare_keeps_long_diagram_source_and_next_paragraph_aligned_after_render");

    let body = "长文\n\n".repeat(24);
    for syntax in ["$$\nx^2 + y^2 = z^2\n$$", "```math\nx^3 + y^3\n```"] {
        let text = format!("{body}{syntax}\n\n{body}");
        open(h, Start::Text(text.clone()))?;
        for n in [
            syntax.find('x').unwrap(),
            0,
            syntax.rfind('\n').unwrap() + 1,
        ] {
            let byte = body.len() + n;
            h.act(&format!("goto:{byte}"));
            let y = h.apply(|ed, w, cx| {
                let index = ed.doc.to_utf16(byte);
                let bounds = ed
                    .bounds_for_range(index..index, Bounds::default(), w, cx)
                    .unwrap();
                f32::from(bounds.origin.y)
            });
            h.key("cmd-alt-/");
            wait_for(h, "multiline formula", |page| bitmaps(page).count() == 1);
            h.apply(|ed, _, _| {
                let (preview, source) = ed.plain_pages().unwrap();
                let image = preview.screen(bitmaps(&preview.page).next().unwrap());
                assert!(image.intersects(preview.area));
                let actual = source.screen(source.page.caret(byte)).y;
                assert!(
                    (y - actual).abs() < 0.1,
                    "{syntax:?} at {n} went from {y} to {actual}"
                );
            });
            h.key("escape");
            assert_eq!(h.source(), text);
        }
    }
    h.pass("plain_compare_keeps_multiline_formula_body_and_delimiters_at_the_writing_caret");

    let graph = "```mermaid\nflowchart TD\nA --> B --> C --> D\n```";
    let broken = "```mermaid\nnot-a-diagram\n```";
    let text = format!("{body}{graph}\n{broken}\n正在阅读\n\n{body}");
    let next = text.find("正在阅读").unwrap();
    open(h, Start::Text(text.clone()))?;
    h.key("cmd-alt-/");
    let next_y = |h: &mut Harness| {
        h.apply(|ed, _, _| {
            let (preview, source) = ed.plain_pages().unwrap();
            let y = preview.screen(preview.page.caret(next)).y;
            assert!((source.screen(source.page.caret(next)).y - y).abs() < 0.1);
            y
        })
    };
    let error = |page: &Page| {
        page.art.iter().find_map(|a| match &a.pic {
            Picture::Text(message, ..) if message.contains("not-a-diagram") => Some(a.rect),
            _ => None,
        })
    };
    let y = next_y(h);
    scroll(h, 730., 250., y - 28.);
    // Resize while both offscreen jobs are in flight.
    h.apply(|ed, w, cx| ed.tick(w, cx));
    for width in [1180., 890.] {
        resize(h, width);
        assert!((next_y(h) - 28.).abs() < 0.1);
        wait_for(h, "diagram and parse error", |page| {
            error(page).is_some() && bitmaps(page).count() == 1
        });
        assert!((next_y(h) - 28.).abs() < 0.1);
    }
    scroll(h, 210., 250., -560.);
    h.apply(|ed, _, _| {
        let (preview, source) = ed.plain_pages().unwrap();
        let image = preview.screen(bitmaps(&preview.page).next().unwrap());
        let message = preview.screen(error(&preview.page).unwrap());
        let first = source.screen(source.page.caret(body.len()));
        let fence = source.screen(source.page.caret(text.find(broken).unwrap()));
        assert!((image.y - first.y).abs() < 0.1);
        assert!(message.y >= image.bottom() && (fence.y - message.y).abs() < 0.1);
        let code = preview
            .page
            .row_at(text.find("not-a-diagram").unwrap())
            .unwrap();
        assert_eq!(code.projection.text, "not-a-diagram");
        assert!(preview.screen(code.rect).y >= message.bottom());
        assert!(preview.screen(code.rect).bottom() <= preview.screen(preview.page.caret(next)).y);
    });
    assert!((next_y(h) - 588.).abs() < 0.1);
    h.key("escape");
    assert_eq!(h.source(), text);
    h.pass(
        "plain_compare_keeps_the_following_paragraph_through_delayed_diagram_failure_and_resize",
    );

    let text = concat!(
        "导言 $x^2$。\n\n",
        "```math\nx + y = z\n```\n",
        "```mermaid\nflowchart LR\nA --> B --> C --> D --> E --> F\n```\n",
        "$$y^2$$\n结语"
    );
    open(h, Start::Text(text.into()))?;
    wait_for(h, "writer figures", |page| bitmaps(page).count() == 4);
    let writing = h.apply(|ed, _, _| bitmaps(&ed.page).collect::<Vec<_>>());
    h.key("cmd-alt-/");
    wait_for(h, "enabled figures", |page| bitmaps(page).count() == 4);
    let figures = painted(h)?;
    h.apply(|ed, _, _| check_source(&ed.plain_pages().unwrap().1.page, text));
    resize(h, 1420.);
    wait_for(h, "expanded figures", |page| bitmaps(page).count() == 4);
    assert!(painted(h)?[2].w > figures[2].w);
    resize(h, 960.);
    h.key("escape");
    assert_eq!(
        h.apply(|ed, _, _| bitmaps(&ed.page).collect::<Vec<_>>()),
        writing
    );

    // Leave during a pending render, then reopen with three features off.
    h.key("cmd-alt-/");
    h.apply(|ed, w, cx| ed.tick(w, cx));
    h.key("escape");
    for setting in ["math", "codeMath", "diagrams"] {
        h.act(&format!("set:{setting}:false"));
    }
    h.key("cmd-alt-/");
    // Display math remains enabled independently of inline and fenced math.
    wait_for(h, "display math only", |page| {
        bitmaps(page).next().is_some() && !page.rows.iter().any(|r| r.projection.text == "$$y^2$$")
    });
    // A late diagram must not replace the disabled code after math finishes.
    let until = Instant::now() + Duration::from_secs(1);
    while Instant::now() < until {
        frame(h);
    }
    assert_eq!(painted(h)?.len(), 1);
    h.apply(|ed, _, _| {
        let (preview, source) = ed.plain_pages().unwrap();
        check_source(&source.page, text);
        for visible in [
            "导言 $x^2$。",
            "x + y = z",
            "flowchart LR",
            "A --> B --> C --> D --> E --> F",
        ] {
            assert!(
                preview
                    .page
                    .rows
                    .iter()
                    .any(|r| r.projection.text == visible),
                "missing {visible}"
            );
        }
    });
    h.key("escape");
    for setting in ["math", "codeMath", "diagrams"] {
        h.act(&format!("set:{setting}:true"));
    }
    assert_eq!(h.source(), text);
    h.pass("plain_compare_honors_math_and_diagram_preferences_and_preserves_writer_figures");
    Ok(())
}
