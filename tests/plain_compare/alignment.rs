use super::*;
use milktown::{editor::PlainPane, paint::Rect};

fn line(pane: &PlainPane, n: usize) -> Rect {
    let row = pane.page.rows.iter().find(|row| row.logical == n).unwrap();
    pane.screen(row.rect)
}

pub(super) fn run(h: &mut Harness, _home: &Path) -> anyhow::Result<()> {
    let text = format!(
        "# 开篇\n[段首](https://example.org/{})\n段尾\n\n两行标题\n======\n收尾",
        "path/".repeat(32)
    );
    open(h, Start::Text(text.clone()))?;
    h.key("cmd-alt-/");
    let wraps = h.apply(|ed, _, _| {
        let (preview, source) = ed.plain_pages().unwrap();
        for n in [0, 1, 4, 6] {
            let a = line(preview, n);
            let b = line(source, n);
            assert!(a.intersects(preview.area) && b.intersects(source.area));
            assert!((a.y - b.y).abs() < 0.1, "line {n} at {} vs {}", a.y, b.y);
        }
        // The URL wraps only in Markdown. Do not pad inside the paragraph.
        assert!(line(source, 2).y > line(source, 1).bottom());
        assert!((line(preview, 2).y - line(preview, 1).bottom()).abs() < 0.1);
        assert!(line(preview, 4).y >= line(source, 3).bottom());
        assert!((line(source, 5).y - line(source, 4).bottom()).abs() < 0.1);
        assert!(line(preview, 6).y >= line(source, 5).bottom());
        assert!(line(source, 1).y >= line(preview, 0).bottom());
        source
            .page
            .rows
            .iter()
            .filter(|row| row.logical == 1)
            .count()
    });
    h.act("zoom-in");
    h.act("zoom-in");
    h.apply(|ed, _, _| {
        let (preview, source) = ed.plain_pages().unwrap();
        assert!(
            source
                .page
                .rows
                .iter()
                .filter(|row| row.logical == 1)
                .count()
                > wraps
        );
        assert!((line(preview, 4).y - line(source, 4).y).abs() < 0.1);
        assert!(line(preview, 4).y >= line(source, 3).bottom());
    });
    h.act("actual");
    h.key("escape");
    assert_eq!(h.source(), text);
    h.pass("plain_compare_aligns_headings_and_whole_multiline_paragraphs");

    let mut long = String::new();
    for n in 0..16 {
        long.push_str(&format!(
            "[链接](https://example.org/{})\n\n短段落 {n}\n\n",
            "long/".repeat(32 + n)
        ));
    }
    long.push_str("|甲|乙|\n|---|---|\n|1|2|\n\n文末");
    open(h, Start::Text(long.clone()))?;
    h.key("cmd-alt-/");
    let top = h.apply(|ed, _, _| line(ed.plain_pages().unwrap().0, 0).y);
    scroll(h, 730., 12., 200.);
    assert_eq!(
        h.apply(|ed, _, _| line(ed.plain_pages().unwrap().1, 0).y),
        top
    );
    for (x, n) in [(210., 6), (730., 18), (210., 38), (730., 54), (210., 10)] {
        let distance = h.apply(|ed, _, _| line(ed.plain_pages().unwrap().1, n).y - 125.);
        scroll(h, x, 250., distance);
        h.apply(|ed, _, _| {
            let (preview, source) = ed.plain_pages().unwrap();
            for pane in [preview, source] {
                let row = line(pane, n);
                assert!(
                    (row.y - 125.).abs() < 0.1,
                    "wheel at {x} left line {n} at {}",
                    row.y
                );
                assert!(row.intersects(pane.area));
            }
        });
    }
    for (x, distance, n) in [(730., 100_000., 68), (210., -100_000., 0)] {
        scroll(h, x, 250., distance);
        h.apply(|ed, _, _| {
            let (preview, source) = ed.plain_pages().unwrap();
            assert!((line(preview, n).y - line(source, n).y).abs() < 0.1);
            for pane in [preview, source] {
                assert!(line(pane, n).intersects(pane.area));
            }
        });
    }
    h.key("escape");
    assert_eq!(h.source(), long);
    h.pass("plain_compare_wheel_in_either_pane_keeps_later_paragraphs_aligned");
    Ok(())
}
