use super::{pointer::hover, *};

fn batch(
    h: &mut Harness,
    width: f32,
    controls: &[&str],
    prepare: impl Fn(&mut Harness, &str) -> (f32, f32),
) -> anyhow::Result<()> {
    let original = h.win;
    let mut pending = Vec::new();
    // One hover delay for a group of independent document windows.
    for &name in controls {
        h.win = h.cx.open_window(size(px(width), px(700.)), |w, app| {
            app.new(|cx| Editor::new(Start::Blank, w, cx))
        })?;
        h.draw();
        h.act("set:statusbar:true");
        let (x, y) = prepare(h, name);
        hover(h, (x, y));
        let before = h.cx.capture_screenshot(h.win.into())?;
        pending.push((h.win, name, x, y, before));
    }
    std::thread::sleep(Duration::from_millis(550));
    for (window, name, x, y, before) in pending {
        h.win = window;
        check(h, width, (x, y), name, &before, true)?;
        h.apply(|_, w, _| w.remove_window());
    }
    h.win = original;
    h.draw();
    Ok(())
}

fn check(
    h: &mut Harness,
    width: f32,
    (x, y): (f32, f32),
    name: &str,
    before: &image::RgbaImage,
    visible: bool,
) -> anyhow::Result<()> {
    tick(h);
    let shown = h.cx.capture_screenshot(h.win.into())?;
    // Compare the band above or below the pointer, outside the hovered
    // control. The caret blink alone must not count as a label.
    let scale = h.apply(|_, w, _| w.scale_factor());
    let start = if y > 650. { y - 34. } else { y + 20. };
    let rows = (start * scale) as u32..((start + 26.) * scale) as u32;
    let cols = ((x - 464.).max(0.) * scale) as u32..((x + 464.).min(width) * scale) as u32;
    let changed = rows
        .map(|j| {
            cols.clone()
                .filter(|&i| before.get_pixel(i, j) != shown.get_pixel(i, j))
                .count()
        })
        .sum::<usize>();
    assert_eq!(
        changed > 300,
        visible,
        "hover label for {name} at ({x}, {y}), {changed} pixels changed"
    );
    Ok(())
}

pub(super) fn paths(h: &mut Harness) -> anyhow::Result<()> {
    for (name, pos) in [("title", (485., 14.)), ("sidebar", (78., 165.))] {
        hover(h, pos);
        let before = h.cx.capture_screenshot(h.win.into())?;
        std::thread::sleep(Duration::from_millis(550));
        check(h, 960., pos, name, &before, true)?;
    }
    h.pass("saved_document_title_and_sidebar_row_show_path_tips_without_opening_the_file");
    Ok(())
}

fn suppressed(h: &mut Harness) -> anyhow::Result<()> {
    let original = h.win;
    super::windows::open(h, Start::Blank)?;
    let doc = "[inline](data:text/plain,chapter)\n\nend";
    h.text(doc);
    let link = h.apply(|ed, _, _| {
        let r = ed.page.caret(3);
        (r.x + 1., r.y + 30. + r.h / 2.)
    });
    for (name, pos) in [
        ("embedded data", link),
        ("blank space", (402., 432.)),
        ("dialog", (180., 685.)),
    ] {
        if name == "dialog" {
            h.act("line-jump");
        }
        hover(h, pos);
        let before = h.cx.capture_screenshot(h.win.into())?;
        std::thread::sleep(Duration::from_millis(550));
        check(h, 960., pos, name, &before, false)?;
    }
    h.key("escape");
    assert_eq!(h.source(), doc);
    h.apply(|_, w, _| w.remove_window());
    h.win = original;
    h.draw();
    h.pass("hover_does_not_show_embedded_data_or_labels_in_blank_space_or_behind_a_dialog");
    Ok(())
}

pub(super) fn exercise(h: &mut Harness) -> anyhow::Result<()> {
    batch(
        h,
        960.,
        &["paragraph", "bold", "list", "more", "statistics"],
        |h, name| {
            h.act("set:toolbar:true");
            h.text("Draft");
            h.key("cmd-a");
            h.key("cmd-b");
            assert_eq!(h.source(), "**Draft**");
            match name {
                "paragraph" => (359., 642.),
                "bold" => (432., 642.),
                "list" => (628., 642.),
                "more" => (666., 642.),
                _ => (895., 687.),
            }
        },
    )?;
    h.pass("toolbar_and_word_count_show_hover_labels_outside_the_active_control");
    batch(h, 960., &["find", "case", "words", "regex"], |h, name| {
        h.key("cmd-f");
        (
            match name {
                "find" => 40.,
                "case" => 719.,
                "words" => 746.,
                _ => 773.,
            },
            44.,
        )
    })?;
    batch(h, 360., &["replace", "options"], |h, name| {
        h.key("cmd-f");
        (if name == "replace" { 16. } else { 260. }, 46.)
    })?;
    h.pass("find_options_have_visible_tips_in_wide_and_compact_windows");

    batch(
        h,
        960.,
        &["selector", "copy", "preview", "reload", "themes"],
        |h, name| {
            h.key("cmd-alt-i");
            match name {
                "selector" => (100., 561.),
                "copy" => (910., 531.),
                "preview" => (881., 531.),
                "reload" => (850., 531.),
                _ => (822., 531.),
            }
        },
    )?;
    h.pass("inspector_selector_copy_preview_reload_and_theme_buttons_explain_themselves_on_hover");

    batch(
        h,
        960.,
        &[
            "resize", "left", "center", "right", "row", "column", "delete",
        ],
        |h, name| {
            h.text("| Heading | Other |\n| --- | --- |\n| One | Two |");
            h.act("goto:3");
            let (x, y) = h.apply(|ed, _, _| {
                let (r, widths) = ed.page.active_table.as_ref().unwrap();
                let top = r.y + 30.;
                let row = ed.page.caret(3);
                match name {
                    "resize" => (r.x - 15., top - 16.),
                    "delete" => (r.right() + 10., top - 16.),
                    "left" => (r.x + 14., top - 16.),
                    "center" => (r.x + 35., top - 16.),
                    "right" => (r.x + 56., top - 16.),
                    "row" => (r.x - 6., row.y + 30. + row.h / 2.),
                    _ => (r.x + widths[0] / 2., top),
                }
            });
            hover(h, (x + 1., y + 1.));
            (x, y)
        },
    )?;
    h.pass("table_resize_alignment_and_drag_handles_show_hover_labels_before_any_edit");

    batch(h, 960., &["link", "command-link", "footnote"], |h, name| {
        let offset = if name == "footnote" {
            h.text("note[^1]\n\n[^1]: **annotation**");
            5
        } else {
            h.act(&format!("set:ctrlLink:{}", name == "command-link"));
            h.text("[chapter](#target)\n\n# Target");
            3
        };
        h.apply(|ed, _, _| {
            let r = ed.page.caret(offset);
            (r.x + 1., r.y + 30. + r.h / 2.)
        })
    })?;
    h.pass("internal_links_and_footnotes_show_targets_when_hovered_without_opening_them");

    batch(h, 960., &["locations", "new file", "heading"], |h, name| {
        if name == "heading" {
            h.text("# Chapter\n\nBody");
            h.act("outline");
            (75., 74.)
        } else {
            h.act("files");
            (if name == "locations" { 100. } else { 12. }, 681.)
        }
    })?;
    h.pass("sidebar_heading_locations_and_new_file_show_tooltips_without_opening_a_panel");
    suppressed(h)
}
