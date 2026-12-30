use super::*;
use milktown::layout::Page;

const GUIDE: &str = "# 沿海骑行指南\n\n用 `git pull` 更新 **路线** 和 [潮汐表](https://example.org/tide)。\n\n沿着海岸线向北，经过灯塔后转入松林。退潮时，栈桥尽头可以看到浅滩上的白鹭。返回码头前，请记下风向和潮位，方便下次出发时查阅。\n\n出发前再检查一次天气。";

fn compare_styles(h: &mut Harness) -> anyhow::Result<()> {
    // Use the actual writing view at exactly the width of the preview.
    resize(h, 480.);
    h.key("cmd-down");
    let gap = GUIDE.find(" pull").unwrap();
    let rows = |page: &Page| {
        page.rows
            .iter()
            .map(|row| {
                (
                    row.projection.text.clone(),
                    row.line.font_size,
                    row.line
                        .runs
                        .iter()
                        .map(|run| run.font_id)
                        .collect::<Vec<_>>(),
                    row.rect.x,
                    row.rect.w,
                    row.rect.h,
                )
            })
            .collect::<Vec<_>>()
    };
    let writing = h.apply(|ed, _, _| rows(&ed.page));
    let shot = h.cx.capture_screenshot(h.win.into())?;
    let (code, link) = h.apply(|ed, w, cx| {
        // The blank inside the code span samples its actual fill, away from ink.
        let pos = ed.doc.to_utf16(gap);
        let r = ed
            .bounds_for_range(pos..pos + 1, Bounds::default(), w, cx)
            .unwrap();
        let scale = w.scale_factor();
        let [red, green, blue, _] = shot
            .get_pixel(
                (f32::from(r.origin.x + r.size.width * 0.5) * scale) as u32,
                (f32::from(r.origin.y + r.size.height * 0.5) * scale) as u32,
            )
            .0;
        let color = u32::from_be_bytes([0, red, green, blue]);
        assert_ne!(color, ed.theme.bg);
        assert_eq!(color, ed.theme.inline);
        (color, ed.theme.accent)
    });
    resize(h, 960.);
    h.key("cmd-alt-/");
    let shot = h.cx.capture_screenshot(h.win.into())?;
    h.apply(|ed, w, _| {
        let (preview, _) = ed.plain_pages().unwrap();
        let page = &preview.page;
        assert_eq!(rows(page), writing);
        let row = page.row_at(gap).unwrap();
        assert_eq!(row.projection.text, "用 git pull 更新 路线 和 潮汐表。");
        let r = preview.screen(row.rect);
        let scale = w.scale_factor();
        let pixel = |x, y| {
            let [red, green, blue, _] = shot.get_pixel(x, y).0;
            u32::from_be_bytes([0, red, green, blue])
        };
        let x = (row.x_at(gap) + row.x_at(gap + 1)) / 2.;
        assert_eq!(
            pixel((x * scale) as u32, ((r.y + r.h / 2.) * scale) as u32),
            code
        );
        let byte = GUIDE.find("潮汐表").unwrap();
        let xs = (row.x_at(byte) * scale) as u32..(row.x_at(byte + "潮汐表".len()) * scale) as u32;
        assert!(
            ((r.y * scale) as u32..(r.bottom() * scale) as u32)
                .any(|y| xs.clone().any(|x| pixel(x, y) == link))
        );
    });
    resize(h, 1600.);
    h.apply(|ed, _, _| {
        let (preview, _) = ed.plain_pages().unwrap();
        assert!(preview.page.rows.len() < writing.len());
    });
    h.key("escape");
    assert_eq!(h.source(), GUIDE);
    Ok(())
}

pub(super) fn run(h: &mut Harness, home: &Path) -> anyhow::Result<()> {
    open(h, Start::Text(GUIDE.into()))?;
    h.act("set:locale:简体中文");
    h.act("theme:GitHub");
    compare_styles(h)?;
    h.act("theme:Night");
    h.act("zoom-in");
    h.act("zoom-in");
    compare_styles(h)?;
    h.pass("plain_compare_matches_writing_fonts_links_inline_code_and_wrapping");

    let themes = home.join("Themes");
    fs::create_dir(&themes)?;
    let css = themes.join("Coast.css");
    fs::write(
        &css,
        "#write { font-family: Georgia; font-size: 18px } #write p code { font-family: Courier; color: #553710; background: #ffe3a0; padding: 2px 6px } #write a { color: #11695f; text-decoration: underline }",
    )?;
    h.act("theme:Coast");
    h.act("zoom-out");
    // The first custom theme also starts WebKit on a fresh runner. Use the
    // layout tests' CSS deadline and continue as soon as the styles apply.
    let deadline = Instant::now() + Duration::from_secs(10);
    while !h.apply(|ed, _, _| {
        ed.theme.inline == 0xffe3a0
            && ed.theme.body == "Georgia"
            && ed.theme.inline_face == "Courier"
    }) {
        assert!(
            Instant::now() < deadline,
            "waiting for Coast CSS, got {:?}",
            h.apply(|ed, _, _| (
                ed.theme.body.clone(),
                ed.theme.inline_face.clone(),
                ed.theme.inline,
                ed.visible_notice().map(str::to_owned),
            ))
        );
        h.apply(|ed, w, cx| ed.tick(w, cx));
        mac::call("pump", json!({"seconds":0.01}));
        h.draw();
    }
    compare_styles(h)?;
    h.act("actual");
    h.act("theme:GitHub");
    h.act("set:locale:System");
    fs::remove_file(css)?;
    fs::remove_dir(themes)?;
    h.pass("plain_compare_preserves_local_css_and_zoom");

    for theme in ["GitHub", "Night"] {
        table_controls(h, theme)?;
    }
    h.pass("plain_compare_hides_table_handles_toolbar_and_caret_and_preserves_selection");

    for (text, marker, content) in [
        ("# **北岸**", "**", "北岸"),
        ("```rust\nlet n = 1;\n```", "```", "let n = 1;"),
    ] {
        open(h, Start::Text(text.into()))?;
        let (clean, row_y) = read_only_block(h)?;
        h.act("goto:4");
        h.apply(|ed, _, _| assert!(ed.page.rows[0].projection.text.contains(marker)));
        resize(h, 960.);
        h.key("cmd-alt-/");
        check_clean(h, &clean, row_y)?;
        h.apply(|ed, _, _| {
            let (preview, source) = ed.plain_pages().unwrap();
            assert_eq!(preview.page.rows[0].projection.text, content);
            assert!(source.page.rows[0].projection.text.contains(marker));
        });
        h.key("escape");
        assert_eq!(h.source(), text);
    }
    h.pass("plain_compare_hides_heading_markers_and_fence_language_picker");
    Ok(())
}

// One table needs no vertical alignment space. At the same width the entire
// preview, including the margins and toolbar area, should match read-only writing.
fn table_controls(h: &mut Harness, theme: &str) -> anyhow::Result<()> {
    let text = "| 路段 | 景点 |\n| --- | --- |\n| 北岸 | 灯塔 |";
    open(h, Start::Text(text.into()))?;
    h.act(&format!("theme:{theme}"));
    if theme == "Night" {
        h.act("zoom-in");
    }
    h.act("toolbar");
    let (clean, row_y) = read_only_block(h)?;
    let byte = text.find("灯塔").unwrap() + "灯塔".len();
    let caret = h.apply(|ed, _, _| ed.page.caret(byte));
    let y = caret.y + 30. + caret.h / 2.;
    h.click(caret.x, y, false);
    let editing = h.cx.capture_screenshot(h.win.into())?;
    h.apply(|ed, w, _| {
        let scale = w.scale_factor();
        let (rect, widths) = ed.page.active_table.as_ref().unwrap();
        let top = rect.y + 30.;
        let changed = |x: f32, y: f32| {
            let (x, y) = ((x * scale) as u32, (y * scale) as u32);
            editing.get_pixel(x, y) != clean.get_pixel(x, y)
        };
        assert!(changed(rect.x + widths[0] / 2., top - 1.), "column handle");
        assert!(changed(rect.x - 6., y), "row handle");
        assert!(changed(caret.x.round() + 0.5, y), "caret");
        assert!((40..440).any(|x| changed(x as f32, 660.)), "toolbar");
    });
    resize(h, 960.);
    h.key("cmd-alt-/");
    check_clean(h, &clean, row_y)?;
    h.key("escape");
    assert_eq!(h.apply(|ed, _, _| ed.doc.cursor()), byte);
    h.key("shift-left");
    assert_eq!(h.selected(), "塔");
    h.key("cmd-alt-/");
    check_clean(h, &clean, row_y)?;
    h.key("escape");
    assert_eq!(h.selected(), "塔");
    h.key("shift-left");
    assert_eq!(h.selected(), "灯塔");
    h.text("码头");
    assert_eq!(h.source(), text.replace("灯塔", "码头"));
    Ok(())
}

fn read_only_block(h: &mut Harness) -> anyhow::Result<(image::RgbaImage, f32)> {
    resize(h, 480.);
    h.act("readonly");
    let clean = h.cx.capture_screenshot(h.win.into())?;
    let row_y = h.apply(|ed, _, _| ed.page.rows[0].rect.y);
    h.act("readonly");
    Ok((clean, row_y))
}

// Compare the single block and its margins at the painted text position.
// Alignment can move the entire block, including a fence's top padding.
fn check_clean(h: &mut Harness, clean: &image::RgbaImage, row_y: f32) -> anyhow::Result<()> {
    let shot = h.cx.capture_screenshot(h.win.into())?;
    let (scale, dy) = h.apply(|ed, w, _| {
        let (preview, _) = ed.plain_pages().unwrap();
        let first = preview.screen(preview.page.rows[0].rect);
        assert!(first.intersects(preview.area));
        assert_eq!((preview.area.w * w.scale_factor()) as u32, clean.width());
        (w.scale_factor(), first.y - (30. + row_y))
    });
    let top = (31. * scale) as u32;
    let bottom = (670. * scale) as u32;
    let shift = (dy * scale).round() as i32;
    let writing = top.saturating_add_signed(-shift).max(top)..bottom;
    let preview = top.saturating_add_signed(shift).max(top)..bottom;
    for (y, py) in writing.zip(preview) {
        for x in 0..clean.width() {
            assert_eq!(shot.get_pixel(x, py), clean.get_pixel(x, y), "at {x},{y}");
        }
    }
    Ok(())
}
