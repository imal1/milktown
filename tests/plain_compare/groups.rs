use super::*;
use milktown::{editor::PlainPane, paint::Rect};

fn line(pane: &PlainPane, n: usize) -> Rect {
    let row = pane.page.rows.iter().find(|row| row.logical == n).unwrap();
    pane.screen(row.rect)
}

fn aligned(preview: &PlainPane, source: &PlainPane, n: usize) {
    let a = line(preview, n);
    let b = line(source, n);
    assert!(a.intersects(preview.area) && b.intersects(source.area));
    assert!((a.y - b.y).abs() < 0.1, "line {n} at {} vs {}", a.y, b.y);
}

fn check_group(h: &mut Harness, body: &str) -> anyhow::Result<()> {
    let text = format!("# 开篇\n{body}\n\n独立段落");
    let group = 1..1 + body.lines().count();
    let after = group.end + 1;
    open(h, Start::Text(text.clone()))?;
    // The short rendered lines fit at both widths. Only the Markdown URL
    // wraps, so the group should retain the writing view's natural spacing.
    let writing = h.apply(|ed, _, _| {
        ed.page
            .rows
            .iter()
            .filter(|row| group.contains(&row.logical))
            .map(|row| (row.rect.y, row.projection.text.clone()))
            .collect::<Vec<_>>()
    });
    h.key("cmd-alt-/");
    h.apply(|ed, _, _| {
        let (preview, source) = ed.plain_pages().unwrap();
        let top = line(preview, 1).y;
        aligned(preview, source, 1);
        assert!(line(source, 2).y > line(source, 1).bottom());
        let mut rendered = preview
            .page
            .rows
            .iter()
            .filter(|row| group.contains(&row.logical));
        for (y, label) in &writing {
            let row = rendered.next().unwrap();
            assert_eq!(&row.projection.text, label);
            let actual = preview.screen(row.rect).y - top;
            let expected = y - writing[0].0;
            assert!(
                (actual - expected).abs() < 0.1,
                "{label} at {actual}, expected {expected}"
            );
        }
        assert!(rendered.next().is_none());
        let mut lines = source.page.rows.chunk_by(|a, b| a.logical == b.logical);
        let mut y = top;
        for (n, expected) in text.lines().enumerate() {
            let rows = lines.next().unwrap();
            if group.contains(&n) {
                for row in rows {
                    let rect = source.screen(row.rect);
                    assert!((rect.y - y).abs() < 0.1, "unexpected Markdown gap at {n}");
                    y = rect.bottom();
                }
            }
            let shown: String = rows
                .iter()
                .map(|row| row.projection.text.as_str())
                .collect();
            assert_eq!(shown, expected);
        }
        assert!(lines.next().is_none());
        let bottom = line(preview, group.end - 1).bottom().max(y);
        assert!(line(preview, after).y >= bottom);
    });
    for (x, delta, n) in [(730., 5000., after), (210., -5000., 1)] {
        scroll(h, x, 250., delta);
        h.apply(|ed, _, _| {
            let (preview, source) = ed.plain_pages().unwrap();
            aligned(preview, source, n);
        });
    }
    h.key("escape");
    assert_eq!(h.source(), text);
    Ok(())
}

pub(super) fn run(h: &mut Harness) -> anyhow::Result<()> {
    let link = format!("[原文折行](https://example.org/{})", "folder/".repeat(45));
    let mut list = format!(
        "1. {link}\n   - 子项\n     + [ ] 任务\n     续行  \r\n未缩进的续行\n\n   同一项的下一段"
    );
    let mut quote =
        format!("> {link}\n> > 嵌套引用\n> > > 第三层\n省略引用符的续行\n>\n> - 引用中的列表");
    for i in 2..32 {
        list.push_str(&format!("\n{i}. 列表项 {i}"));
    }
    // Enough rendered lines to outgrow the wrapped URL on the right.
    for i in 2..120 {
        quote.push_str(&format!("\n> > 摘录 {i}"));
    }
    check_group(h, &list)?;
    h.pass("plain_compare_keeps_nested_list_items_and_continuations_together");
    check_group(h, &quote)?;
    h.pass("plain_compare_keeps_nested_quotes_and_lazy_continuations_together");

    let text = format!(
        "- {link}\n  1. 子项\n\n- 下一项\n1. {link}\n2. 末项\n> [!NOTE]\n> {link}\n> 引用内\n\n> 新引用"
    );
    open(h, Start::Text(text.clone()))?;
    h.key("cmd-alt-/");
    for (x, delta, starts) in [(210., -5000., [0, 4]), (730., 5000., [6, 10])] {
        scroll(h, x, 250., delta);
        h.apply(|ed, _, _| {
            let (preview, source) = ed.plain_pages().unwrap();
            for n in starts {
                aligned(preview, source, n);
            }
            for n in [3, 5, 8] {
                assert!(line(preview, n).y < line(source, n).y);
            }
        });
    }
    h.key("escape");
    assert_eq!(h.source(), text);
    h.pass("plain_compare_realigns_distinct_top_level_lists_and_quotes");
    Ok(())
}
