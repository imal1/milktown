use super::Harness;
use milktown2::{
    document::Document,
    layout::{Modes, Typesetter},
    markdown::{Features, project},
    media::Media,
    theme::Theme,
};
use unicode_segmentation::UnicodeSegmentation;

pub(super) fn check(h: &mut Harness) {
    h.apply(|ed, window, _| {
        for (name, zoom) in [
            ("GitHub", 1.),
            ("Gothic", 1.25),
            ("Night", 1.),
            ("Whitey", 1.1),
        ] {
            let theme = Theme::new(&ed.prefs, name);
            let mut media = Media::default();
            for source in [
                "前 `let first = 中文` ==标记 text== *a* `e\u{301}👩‍👧‍👧🦀` 结束".repeat(2),
                "English **word** [link](x) `A🦀文` ==数字== 影子图 · ".repeat(103),
                "同一个中文单行段落里有 office coffee e\u{301}👩‍👧‍👧 两个单词。".repeat(73),
                format!("首 `{}` 尾", "文本xyz 👩‍👧‍👧 ".repeat(225)),
                "纯中文段落，包含中文引号“和”以及一些标点。".repeat(138),
            ] {
                let mut doc = Document::new(&source);
                doc.readonly = true;
                let line = &doc.index.lines[0];
                let expected = project(line, None, 0..line.raw.len(), Features::default()).text;
                let edges: Vec<_> = source
                    .grapheme_indices(true)
                    .map(|(i, _)| i)
                    .chain([source.len()])
                    .collect();
                let mut engine = Typesetter {
                    window,
                    doc: &doc,
                    mode: Modes {
                        zoom,
                        ..Default::default()
                    },
                    path: None,
                    theme: &theme,
                    prefs: &ed.prefs,
                    media: &mut media,
                };
                for width in [157., 386., 743.] {
                    let page = engine.build(width);
                    let mut joined = String::new();
                    for row in &page.rows {
                        let view = &row.projection;
                        assert_eq!(&*row.line.text, view.text);
                        assert_eq!(row.line.len(), view.text.len());
                        assert!(row.rect.w.is_finite() && row.rect.w > 0.);
                        joined.push_str(&view.text);
                        for (i, _) in view.text.grapheme_indices(true) {
                            let p = row.base + view.source_at(i);
                            assert!(
                                edges.binary_search(&p).is_ok(),
                                "grapheme {name}, {i} at {p}"
                            );
                            if view.visible_at(p) != i || i == 0 {
                                continue;
                            }
                            let x = row.x_at(p);
                            let hit = row.offset(x);
                            assert_eq!(
                                hit, p,
                                "round trip {name}, {width}, byte {i}, {:?}",
                                view.text
                            );
                        }
                        for x in [0., row.rect.w * 0.33, row.rect.w * 0.74, row.rect.w] {
                            let p = row.offset(row.rect.x + x);
                            assert!(edges.binary_search(&p).is_ok(), "cluster {p}");
                        }
                    }
                    assert_eq!(joined, expected);
                }
            }
        }
    });
    h.pass("segmented_paragraph_and_inline_code_wrap_selection_grapheme_hit_round_trip");
}
