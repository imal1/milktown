use super::*;
use milktown::{editor::PlainPane, layout::Picture, paint::Rect};

fn first(pane: &PlainPane, line: usize) -> Rect {
    let row = pane.page.rows.iter().find(|r| r.logical == line).unwrap();
    pane.screen(row.rect)
}

// Every source line of a block follows the previous one without alignment
// gaps, including visual wraps, empty lines and hidden delimiters.
fn markdown(pane: &PlainPane, start: usize, block: &str) -> f32 {
    let mut lines = pane
        .page
        .rows
        .chunk_by(|a, b| a.logical == b.logical)
        .skip(start);
    let mut y = first(pane, start).y;
    for (i, raw) in block.split('\n').enumerate() {
        let rows = lines.next().unwrap();
        assert_eq!(rows[0].logical, start + i);
        let mut shown = String::new();
        for row in rows {
            let rect = pane.screen(row.rect);
            assert!((rect.y - y).abs() < 0.1, "gap before {raw:?}");
            shown.push_str(&row.projection.text);
            y = rect.bottom();
        }
        assert_eq!(shown, raw.strip_suffix('\r').unwrap_or(raw));
    }
    y
}

pub(super) fn run(h: &mut Harness) -> anyhow::Result<()> {
    let table = concat!(
        "| 项^2^ | 甲 | 乙 | 丙 | 丁 | 戊 | 己 | 总 |\n",
        "| :-- | --: | --- | --- | --- | --- | --- | ---: |\r\n",
        "| 北京 | | 2 | | 4 | 5 | 6 | 17 |\n",
        "| 多行单元格折行后仍能看清最后一列 | 1 | 2 | 3 | 4 | 5 | 6 | 21 |  "
    );
    let text = format!("预算\r\n{table}\n下一段");
    open(h, Start::Text(text.clone()))?;
    h.key("cmd-alt-/");
    h.apply(|ed, _, _| {
        let (preview, source) = ed.plain_pages().unwrap();
        let top = preview
            .page
            .art
            .iter()
            .filter(|art| matches!(art.pic, Picture::Fill(_)))
            .map(|art| preview.screen(art.rect).y)
            .reduce(f32::min)
            .unwrap();
        let header = first(source, 1);
        assert!(
            (header.y - top).abs() < 0.1,
            "table starts at {top}, header at {}",
            header.y
        );
        let source_bottom = markdown(source, 1, table);
        let mut bottom = 0f32;
        for row in preview
            .page
            .rows
            .iter()
            .filter(|r| (1..=4).contains(&r.logical))
        {
            let r = preview.screen(row.rect);
            assert!(
                r.x >= preview.area.x && r.right() <= preview.area.right(),
                "table cell {:?} ends at {} beyond {}",
                row.projection.text,
                r.right(),
                preview.area.right()
            );
            bottom = bottom.max(r.bottom());
        }
        assert!(preview.page.rows.iter().filter(|r| r.logical == 4).count() > 8);
        assert!(!preview.page.rows.iter().any(|r| r.logical == 2));
        let after = first(preview, 5);
        assert!((after.y - first(source, 5).y).abs() < 0.1);
        assert!(bottom > source_bottom);
        assert!(after.y >= bottom);
    });
    h.key("escape");
    assert_eq!(h.source(), text);
    h.pass("plain_compare_keeps_all_columns_and_wrapped_rows_of_a_wide_table");

    let text = format!(
        "|{}末|\n|{}\n| 空 | |\n表后",
        "甲|".repeat(15),
        "---|".repeat(16)
    );
    open(h, Start::Text(text.clone()))?;
    h.key("cmd-alt-/");
    let pan = |h: &mut Harness, x, pixels| {
        h.cx.update_window(h.win.into(), |_, w, cx| {
            w.dispatch_event(
                PlatformInput::Scroll(gpui::ScrollEvent {
                    position: point(px(x), px(180.)),
                    delta: gpui::ScrollDelta::Pixels(point(px(pixels), px(0.))),
                    ..Default::default()
                }),
                cx,
            );
        })
        .unwrap();
        h.draw();
    };
    let cells = |h: &mut Harness| {
        h.apply(|ed, _, _| {
            let (preview, source) = ed.plain_pages().unwrap();
            let mut header = preview.page.rows.iter().filter(|r| r.logical == 0);
            let a = preview.screen(header.next().unwrap().rect);
            let mut previous = a;
            for col in header {
                let next = preview.screen(col.rect);
                assert!(previous.right() <= next.x && next.w > 0.);
                previous = next;
            }
            assert!((first(preview, 3).y - first(source, 3).y).abs() < 0.1);
            (a, previous, first(source, 0), preview.area)
        })
    };
    let initial = cells(h);
    assert!(initial.0.intersects(initial.3) && !initial.1.intersects(initial.3));
    pan(h, 730., -5000.);
    assert_eq!(cells(h), initial);
    pan(h, 210., -5000.);
    let (left, right, source_header, area) = cells(h);
    assert!(
        right.x > area.x && right.right() <= area.right(),
        "last column ends at {} beyond {}",
        right.right(),
        area.right()
    );
    assert!(left.right() < area.x);
    assert_eq!(source_header, initial.2);
    pan(h, 210., 5000.);
    assert_eq!(cells(h), initial);
    pan(h, 210., -5000.);
    resize(h, 1680.);
    let wide = cells(h);
    assert!(wide.0.x >= wide.3.x && wide.1.right() <= wide.3.right());
    pan(h, 210., -5000.);
    assert_eq!(cells(h), wide);
    h.key("escape");
    assert_eq!(h.source(), text);
    h.pass("plain_compare_horizontal_scroll_reaches_overflowing_cells_only_in_preview");

    let code = format!(
        "````rust\r\nlet s = \"{}\";  \n```\n\n````",
        "甲乙丙".repeat(30)
    );
    let diagram = format!(
        "```mermaid\nflowchart LR\n{}    A --> B\n```",
        "    %% 说明  \n".repeat(56)
    );
    let blocks = [
        code.as_str(),
        "~~~text\n~~~",
        "$$\r\nx^2 = 4  \n$$",
        "$$z=3$$",
        diagram.as_str(),
    ];
    let text = format!("{}\n图后段落", blocks.join("\n"));
    open(h, Start::Text(text.clone()))?;
    h.key("cmd-alt-/");
    let after = h.apply(|ed, _, _| {
        let (preview, source) = ed.plain_pages().unwrap();
        assert!(preview.page.rows.iter().filter(|r| r.logical == 1).count() > 1);
        assert!(
            preview
                .page
                .rows
                .iter()
                .all(|r| !matches!(r.logical, 0 | 4..=7 | 9))
        );
        let mut panels = preview
            .page
            .art
            .iter()
            .filter(|art| matches!(art.pic, Picture::Panel(..) | Picture::Bitmap(_)));
        let mut n = 0;
        let mut bottom = preview.area.y;
        for block in blocks {
            let panel = preview.screen(panels.next().unwrap().rect);
            let opener = first(source, n);
            assert!(
                (opener.y - panel.y).abs() < 0.1,
                "line {n} at {} vs {}",
                opener.y,
                panel.y
            );
            assert!(panel.y >= bottom);
            bottom = panel.bottom().max(markdown(source, n, block));
            n += block.lines().count();
        }
        assert!(panels.next().is_none());
        assert!(first(preview, n).y >= bottom);
        n
    });
    scroll(h, 730., 250., 100_000.);
    h.apply(|ed, _, _| {
        let (preview, source) = ed.plain_pages().unwrap();
        let a = first(preview, after);
        let b = first(source, after);
        assert!(a.intersects(preview.area) && b.intersects(source.area));
        assert!((a.y - b.y).abs() < 0.1 && a.y >= first(source, after - 1).bottom());
    });
    h.key("escape");
    assert_eq!(h.source(), text);
    h.pass("plain_compare_aligns_consecutive_fences_formulas_and_sixty_line_diagram");

    for block in [
        "~~~",
        "````md\n```\r\n# 仍是代码  \n",
        "$$\n\nx + y = z  ",
        "~~~mermaid\nflowchart LR\nA --> B",
    ] {
        open(h, Start::Text(block.into()))?;
        h.key("cmd-alt-/");
        h.apply(|ed, _, _| {
            let (preview, source) = ed.plain_pages().unwrap();
            let mut panels = preview
                .page
                .art
                .iter()
                .filter(|art| matches!(art.pic, Picture::Panel(..) | Picture::Bitmap(_)));
            let panel = preview.screen(panels.next().unwrap().rect);
            assert!(panels.next().is_none());
            assert!(panel.intersects(preview.area) && panel.h > 0.);
            assert!((panel.y - first(source, 0).y).abs() < 0.1);
            assert!(markdown(source, 0, block) <= source.area.bottom());
        });
        h.key("escape");
        assert_eq!(h.source(), block);
    }
    h.pass("plain_compare_preserves_incomplete_fences_through_end_of_document");
    Ok(())
}
