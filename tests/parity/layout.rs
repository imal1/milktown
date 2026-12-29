use super::Harness;
use gpui::{Bounds, EntityInputHandler};
use std::path::Path;

#[path = "layout_media.rs"]
mod media;
#[path = "layout_theme.rs"]
mod theme;

pub(super) fn exercise(parent: &mut Harness, home: &Path) -> anyhow::Result<()> {
    let mut h = Harness::new();
    theme::exercise(&mut h, home)?;
    bidi(&mut h)?;
    media::exercise(&mut h, home)?;
    spelling(&mut h)?;
    mixed_table(&mut h);
    code_tabs(&mut h);
    superscript(&mut h);
    sparse_navigation(&mut h);
    clusters(&mut h);
    empty_formula(&mut h);
    months(&mut h);
    parent.checks.extend(h.checks);
    Ok(())
}

fn bidi(h: &mut Harness) -> anyhow::Result<()> {
    let text = "Notes אבגד سلام `git pull` ==new tag== tail";
    h.key("cmd-a");
    h.text(text);
    for theme in ["GitHub", "Gothic"] {
        h.act(&format!("theme:{theme}"));
        let (a, b) = h.apply(|ed, w, cx| {
            let mut stop = |i| ed.bounds_for_range(i..i, Bounds::default(), w, cx).unwrap();
            (stop(7), stop(8))
        });
        // The visual order inside the Hebrew word is right to left.
        assert!(a.origin.x > b.origin.x);
        h.click(
            b.origin.x.into(),
            (b.origin.y + b.size.height * 0.5).into(),
            false,
        );
        h.text("茶");
        assert_eq!(h.source(), text.replace("אב", "אב茶"));
        h.key("cmd-z");
        assert_eq!(h.source(), text);

        let shot = h.cx.capture_screenshot(h.win.into())?;
        h.apply(|ed, w, cx| {
            for (word, color) in [("git pull", ed.theme.inline), ("new tag", ed.theme.mark)] {
                let i = text.find(word).unwrap() + 3;
                let gap = text[..i].encode_utf16().count();
                let r = ed
                    .bounds_for_range(gap..gap + 1, Bounds::default(), w, cx)
                    .unwrap();
                let x = f32::from(r.origin.x + r.size.width * 0.5) * w.scale_factor();
                let y = f32::from(r.origin.y + r.size.height * 0.5) * w.scale_factor();
                let [red, green, blue, _] = shot.get_pixel(x as u32, y as u32).0;
                assert_eq!(
                    u32::from_be_bytes([0, red, green, blue]),
                    color,
                    "{theme} {word}"
                );
            }
        });
    }
    h.act("theme:GitHub");
    h.pass("bidi_caret_click_edits_hebrew_and_preserves_inline_code_and_mark_colors");
    Ok(())
}

fn wait_for(h: &mut Harness, name: &str, ready: impl Fn(&milktown::editor::Editor) -> bool) {
    use std::time::{Duration, Instant};
    let deadline = Instant::now() + Duration::from_secs(10);
    while !h.apply(|ed, _, _| ready(ed)) {
        assert!(Instant::now() < deadline, "waiting for {name}");
        super::mac::call("pump", serde_json::json!({"seconds":0.01}));
        h.apply(|ed, w, cx| ed.tick(w, cx));
        h.draw();
    }
}

fn spelling(h: &mut Harness) -> anyhow::Result<()> {
    let source = "12345 qwxzqzjlp.\n\n67890";
    // A machine without a dictionary must show no marks for the same text.
    let ranges = super::mac::call("spell", serde_json::json!({"text":source,"grammar":false}));
    let flagged = !ranges.as_array().unwrap().is_empty();
    h.key("cmd-a");
    h.text(source);
    h.act("set:spell:true");
    h.key("cmd-up");
    h.key("cmd-;");
    wait_for(h, "spelling result", |ed| {
        !ed.doc.selected().is_empty()
            || matches!(
                ed.visible_notice(),
                Some("No spelling errors found" | "未发现拼写错误")
            )
    });
    assert_eq!(h.selected(), if flagged { "qwxzqzjlp" } else { "" });
    let underlined = |h: &mut Harness| -> anyhow::Result<bool> {
        let (r, scale) = h.apply(|ed, w, cx| {
            (
                ed.bounds_for_range(6..15, Bounds::default(), w, cx)
                    .unwrap(),
                w.scale_factor(),
            )
        });
        let shot = h.cx.capture_screenshot(h.win.into())?;
        let bottom = f32::from(r.bottom()) * scale;
        let xs = (f32::from(r.left()) * scale) as u32..(f32::from(r.right()) * scale) as u32;
        Ok(((bottom - 4. * scale) as u32..bottom as u32).any(|y| {
            xs.clone().any(|x| {
                let [red, green, blue, _] = shot.get_pixel(x, y).0;
                red > 180 && green < 150 && blue < 150
            })
        }))
    };
    h.key("cmd-down");
    assert_eq!(underlined(h)?, flagged);
    h.act("goto:8");
    assert!(!underlined(h)?);
    h.key("cmd-up");
    assert_eq!(underlined(h)?, flagged);
    h.act("set:spell:false");
    assert!(!underlined(h)?);
    assert_eq!(h.source(), source);
    h.pass("spelling_underlines_disappear_inside_the_word_and_return_when_the_caret_leaves");
    Ok(())
}

fn mixed_table(h: &mut Harness) {
    let text = concat!(
        "| Label | Name | Note |\n|---|---|---|\n",
        "| First ==coast== trip | River אבגד small bay | East<br> |\n",
        "| One |\n| Two | North | Sea |\n",
        "| Hours | &nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp; | Sea |\n\nEnd"
    );
    h.key("cmd-a");
    h.text(text);
    let east = text.find("East").unwrap();
    let below = text.find("One").unwrap();
    h.apply(|ed, _, _| {
        let page = &ed.page;
        let east = page.row_at(east).unwrap();
        let after = page.caret(below);
        // A trailing break reserves an empty line before the following row.
        assert!(page.rows.iter().any(|r| r.logical == east.logical
            && r.projection.text.is_empty()
            && r.rect.x == east.rect.x
            && r.rect.y >= east.rect.bottom()
            && r.rect.bottom() <= after.y));
        let word = page.row_at(text.find("coast").unwrap()).unwrap();
        assert!(word.projection.text.contains("coast"));
        let gap = page.row_at(text.find("&nbsp;").unwrap()).unwrap();
        assert_eq!(gap.projection.text, "\u{a0}".repeat(12));
    });
    h.act(&format!("goto:{}", text.find("Two").unwrap()));
    h.key("up");
    h.text("第");
    assert_eq!(h.source(), text.replace("One", "第One"));
    h.key("cmd-z");
    assert_eq!(h.source(), text);
    h.pass("mixed_direction_table_keeps_trailing_break_and_vertical_edit_in_first_column");
}

fn code_tabs(h: &mut Harness) {
    let start = "a".repeat(264);
    let end = "measure ".repeat(400);
    let text = format!("```text\n{start}\t{end}\n```\n\nEnd");
    let tab = text.find('\t').unwrap();
    h.act("set:codeIndent:8");
    h.act("set:codeWrap:true");
    h.key("cmd-a");
    h.text(&text);
    h.act(&format!("goto:{tab}"));
    h.apply(|ed, _, _| {
        let visible: String = ed
            .page
            .rows
            .iter()
            .filter(|row| row.logical == 1)
            .map(|row| row.projection.text.as_str())
            .collect();
        assert_eq!(visible, format!("{start}        {end}"));
    });
    h.key("shift-right");
    assert_eq!(h.selected(), "\t");
    h.text("!");
    assert_eq!(h.source(), text.replace('\t', "!"));
    h.key("cmd-z");
    assert_eq!(h.source(), text);
    h.key("cmd-down");
    h.pass("long_wrapped_code_expands_the_tab_but_selects_and_replaces_one_source_byte");
}

fn superscript(h: &mut Harness) {
    use milktown::layout::Picture;
    let power = "123456789".repeat(10);
    let text = format!("Before ^{power}^ after the power\n\nEnd");
    h.act("theme:Whitey");
    h.act("set:width:300");
    h.act("set:sup:true");
    h.key("cmd-a");
    h.text(&text);
    assert_eq!(h.source(), text);
    h.apply(|ed, _, _| {
        let page = &ed.page;
        let raised: Vec<_> = page
            .art
            .iter()
            .filter_map(|art| match &art.pic {
                Picture::Inline(line) if line.text.as_ref() == power => Some(art.rect),
                _ => None,
            })
            .collect();
        assert_eq!(raised.len(), 1);
        let r = raised[0];
        assert!(r.w > 300.);
        assert!(r.y > page.caret(0).y && r.bottom() <= page.caret(text.find("after").unwrap()).y);
    });
    h.act("goto:9");
    h.text("0");
    assert_eq!(h.source(), text.replace("^1", "^10"));
    h.key("cmd-z");
    h.act("theme:GitHub");
    h.act("set:width:0");
    assert_eq!(h.source(), text);
    h.pass("oversized_superscript_wraps_as_one_run_and_can_be_edited_inside_the_delimiters");
}

fn sparse_navigation(h: &mut Harness) {
    let text = format!(
        "| Label | Day | Night |\n|---|---|---|\n| Lake |\n\n```text\n{}\n```",
        "a".repeat(150)
    );
    h.act("set:codeWrap:false");
    h.key("cmd-a");
    h.text(&text);
    let end = text.rfind("\n```").unwrap();
    h.act(&format!("goto:{end}"));
    h.apply(|ed, _, _| assert!(ed.page.caret(end).x > ed.page.width));
    h.key("up");
    h.text("!");
    assert_eq!(h.source(), text.replace("Lake", "Lake!"));
    h.key("cmd-z");
    h.act("set:codeWrap:true");
    assert_eq!(h.source(), text);
    h.pass("up_from_unwrapped_code_beyond_a_sparse_table_returns_to_the_last_existing_cell");
}

fn clusters(h: &mut Harness) {
    let text = "कि नमस्ते, ==किरण==, བོད་ སྐད་ 👩🏽‍🔬 e\u{301}\u{327} tail";
    h.key("cmd-a");
    h.text(text);
    for word in ["कि", "👩🏽‍🔬", "e\u{301}\u{327}"] {
        let start = text.find(word).unwrap();
        h.act(&format!("goto:{start}"));
        h.key("shift-right");
        assert_eq!(h.selected(), word);
        h.text("茶");
        assert_eq!(h.source(), text.replacen(word, "茶", 1));
        h.key("cmd-z");
        assert_eq!(h.source(), text);
    }
    h.pass("combining_marks_indic_and_emoji_are_each_edited_as_one_grapheme_next_to_rich_text");
}

fn empty_formula(h: &mut Harness) {
    let text = "Area $$ $$ in units\n\nEnd";
    let preview = |h: &mut Harness| h.apply(|ed, _, _| ed.page.preview.is_some());
    h.act("set:mathPreview:true");
    h.key("cmd-a");
    h.text(text);
    h.act("goto:7");
    assert!(!preview(h));
    h.text("x");
    assert_eq!(h.source(), text.replace("$$ $$", "$$x $$"));
    assert!(preview(h));
    h.key("cmd-z");
    assert_eq!(h.source(), text);
    assert!(!preview(h));
    h.pass("whitespace_only_inline_formula_waits_for_a_value_before_showing_a_preview");
}

// Start a fresh text system per package. The normal editor keeps its bundled fonts.
pub(crate) fn fallback_font_input() {
    let mut h = Harness::new();
    h.text("Draft 手记");
    h.apply(|ed, w, cx| {
        let glyph = ed.bounds_for_range(6..7, Bounds::default(), w, cx).unwrap();
        assert!(glyph.size.width > gpui::px(0.));
    });
    h.act("goto:6");
    h.key("shift-right");
    assert_eq!(h.selected(), "手");
    h.text("笔");
    assert_eq!(h.source(), "Draft 笔记");
    h.key("cmd-z");
    assert_eq!(h.source(), "Draft 手记");
}

fn months(h: &mut Harness) {
    let text = concat!(
        "|01|02|03|04|05|06|07|08|09|10|11|12|\n",
        "|---|---|---|---|---|---|---|---|---|---|---|---|\n",
        "|a|b|c|d|e|f|g|h|i|j|k|l|"
    );
    h.act("set:width:500");
    h.key("cmd-a");
    h.text(text);
    let columns = |h: &mut Harness| {
        h.apply(|ed, _, _| {
            let xs: Vec<f32> = ed
                .page
                .rows
                .iter()
                .filter(|r| r.logical == 0)
                .map(|r| r.rect.x)
                .collect();
            assert_eq!(xs.len(), 12);
            let width = xs[1] - xs[0];
            assert!(
                width > 0.
                    && xs
                        .windows(2)
                        .all(|pair| (pair[1] - pair[0] - width).abs() < 0.01)
            );
            width
        })
    };
    let initial = columns(h);
    h.act("zoom-in");
    assert!(columns(h) > initial);
    h.act(&format!("goto:{}", text.find("12").unwrap()));
    h.key("down");
    h.text("X");
    assert_eq!(h.source(), text.replace("|l|", "|Xl|"));
    h.key("cmd-z");
    h.act("zoom-out");
    assert_eq!(columns(h), initial);
    h.act("set:width:0");
    assert_eq!(h.source(), text);
    h.pass("zoom_keeps_twelve_month_columns_even_and_the_last_cell_editable");
}
