use super::*;
use milktown::{
    layout::Picture,
    paint::{Brush, SYSTEM},
};

pub(super) fn run(h: &mut Harness, home: &Path) -> anyhow::Result<()> {
    let long = "一二三四五六七八九十".repeat(8);
    let text = format!(
        "# 核对\r\n+ **原样**  \n\t* 子项\t尾 \r\n  - e\u{301} 🍃  \n\r\n\n   \r\n07) {long}  \n末行\t \r\n"
    );
    let path = home.join("行尾.md");
    fs::write(&path, &text)?;
    open(h, Start::Path(path.clone()))?;
    h.key("cmd-alt-/");
    let check = |h: &mut Harness| {
        h.apply(|ed, _, _| {
            let (_, source) = ed.plain_pages().unwrap();
            let mut labels = source.page.art.iter().filter_map(|a| match &a.pic {
                Picture::Text(s, ..) => Some((s, a.rect)),
                _ => None,
            });
            let mut lines = source.page.rows.chunk_by(|a, b| a.logical == b.logical);
            let mut offset = 0;
            for (n, raw) in text.split('\n').enumerate() {
                let (label, rect) = labels.next().unwrap();
                let rows = lines.next().unwrap();
                assert_eq!(label, &(n + 1).to_string());
                assert_eq!(rect.y, rows[0].rect.y);
                assert!(source.screen(rect).intersects(source.area));
                let mut shown = String::new();
                for row in rows {
                    assert_eq!(row.range().start, offset);
                    offset = row.range().end;
                    assert!(source.screen(row.rect).intersects(source.area));
                    shown.push_str(&row.projection.text);
                }
                let body = raw.strip_suffix('\r').unwrap_or(raw);
                assert_eq!(&text[rows[0].range().start..offset], body);
                // A tab spans a whole stop on screen, but just one source byte.
                match body {
                    "\t* 子项\t尾 " => {
                        assert_eq!(shown, "    * 子项    尾 ");
                        let row = &rows[0];
                        let start = row.range().start;
                        let end = row.x_at(start + 1);
                        assert!(end - row.rect.x > 3. * (row.x_at(start + 2) - end));
                        assert_eq!(row.offset(end), start + 1);
                    }
                    "末行\t " => assert_eq!(shown, "末行   "),
                    _ => assert_eq!(shown, body),
                }
                offset += raw.len() - body.len() + 1;
            }
            assert!(labels.next().is_none() && lines.next().is_none());
            source.page.rows.len()
        })
    };
    let narrow = check(h);
    resize(h, 1680.);
    assert!(check(h) < narrow);
    h.key("escape");
    assert_eq!(h.source(), text);
    assert_eq!(fs::read(&path)?, text.as_bytes());
    h.pass("plain_compare_numbers_logical_lines_and_preserves_mixed_endings_tabs_and_spaces_after_resize");

    let text = "行\r\n".repeat(99);
    open(h, Start::Text(text.clone()))?;
    h.key("cmd-alt-/");
    for _ in 0..10 {
        h.act("zoom-in");
    }
    scroll(h, 730., 250., 100_000.);
    h.apply(|ed, w, cx| {
        let (_, source) = ed.plain_pages().unwrap();
        let last = source.page.rows.last().unwrap();
        let mark = source
            .page
            .art
            .iter()
            .find_map(|a| match &a.pic {
                Picture::Text(s, color, size, _) if s == "100" => Some((a.rect, s, color, size)),
                _ => None,
            })
            .unwrap();
        let (rect, label, color, size) = mark;
        assert!(source.screen(rect).intersects(source.area));
        assert_eq!(rect.y, last.rect.y);
        assert!(rect.right() < last.rect.x);
        let number = Brush { w, cx }.line(label, gpui::font(SYSTEM), *size, *color);
        let width = f32::from(number.width());
        assert!(
            width <= rect.w,
            "line {label} needs {width} but has {}",
            rect.w
        );
    });
    h.act("actual");
    h.key("escape");
    assert_eq!(h.source(), text);
    h.pass("plain_compare_zoom_preserves_full_number_on_final_empty_line");
    Ok(())
}
