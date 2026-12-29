use super::*;

fn check_edit(h: &mut Harness, text: &str, x: f32, y: f32, expected: usize) {
    jump::double_click(h, x, y);
    assert!(h.apply(|ed, _, _| ed.plain_pages().is_none() && !ed.is_checked("source")));
    assert_eq!(h.selected(), "");
    assert_eq!(h.source(), text);
    h.text("新");
    assert_eq!(
        h.source(),
        format!("{}新{}", &text[..expected], &text[expected..])
    );
    h.key("cmd-z");
    assert_eq!(h.source(), text);
}

fn click_text(h: &mut Harness, text: &str, source: bool, click: &str, target: &str) {
    h.key("cmd-alt-/");
    let at = text.find(click).unwrap();
    let r = h.apply(|ed, _, _| {
        let (left, right) = ed.plain_pages().unwrap();
        let pane = if source { right } else { left };
        let r = pane.screen(pane.page.caret(at));
        assert!(r.intersects(pane.area), "{click}: {r:?}");
        r
    });
    check_edit(
        h,
        text,
        r.x + 1.,
        r.y + r.h * 0.5,
        text.find(target).unwrap(),
    );
}

pub(super) fn run(h: &mut Harness, home: &Path) -> anyhow::Result<()> {
    let text = "前文\r\n\r\n### 标题\n\n- 父项\n  - [x] 子项\n    续行\n\n> > 深层引用\n\n尾段";
    let path = home.join("双击标记.md");
    fs::write(&path, text)?;
    open(h, Start::Path(path.clone()))?;
    for width in [960., 680.] {
        resize(h, width);
        for (marker, content) in [
            ("###", "标题"),
            ("- 父", "父项"),
            ("[x]", "子项"),
            ("    续", "续行"),
            ("> >", "深层引用"),
        ] {
            for source in [true, false] {
                h.key("cmd-up");
                h.key("shift-right");
                assert_eq!(h.selected(), "前");
                click_text(
                    h,
                    text,
                    source,
                    if source { marker } else { content },
                    content,
                );
                assert!(h.apply(|ed, _, _| !ed.doc.dirty() && ed.disabled("undo")));
            }
        }
    }
    assert_eq!(fs::read(path)?, text.as_bytes());
    h.pass("plain_compare_double_click_heading_nested_list_and_quote_markers_in_both_layouts");

    let text = format!(
        "开篇\n\n| 名称 | 说明 | 总额 |\r\n| :-- | :----: | --: |\n| 甲 | 详情{}锚点 | 七 |\n\n尾段",
        "需换行的单元格".repeat(8)
    );
    open(h, Start::Text(text.clone()))?;
    for width in [960., 680.] {
        resize(h, width);
        h.key("cmd-alt-/");
        h.apply(|ed, _, _| {
            let (preview, source) = ed.plain_pages().unwrap();
            for pane in [preview, source] {
                let y = |s| pane.page.caret(text.find(s).unwrap()).y;
                assert!(y("锚点") > y("详情"));
            }
        });
        h.key("escape");
        for source in [false, true] {
            for value in ["锚点", "七"] {
                click_text(h, &text, source, value, value);
            }
        }
        click_text(h, &text, true, "| 甲", "甲");
        click_text(h, &text, true, ":----:", "详情");
        click_text(h, &text, true, "--: |\n", "七");
    }
    let text = "| 名称 | 尺寸 | 总额 |\n| :-- | :----: | --: |\n| 甲 |";
    open(h, Start::Text(text.into()))?;
    click_text(h, text, true, ":----:", " | 总额");
    let text = "|名称|尺寸|总额|\n|:--|:----:|--:|\n|甲|  |七|";
    open(h, Start::Text(text.into()))?;
    click_text(h, text, true, ":----:", " |七");
    h.pass("plain_compare_double_click_wrapped_table_cells_and_rules_stays_in_the_column");

    let text = "两行标题\r\n===\n\n```rs\n第一行\r\n最后行\n```\n\n$$\nα+1\n$$\n\n~~~\n~~~\n\n后文";
    open(h, Start::Text(text.into()))?;
    for (marker, target) in [
        ("===", "\r\n==="),
        ("```rs", "第一行"),
        ("```\n\n", "\n```\n\n"),
        ("$$\nα", "α+1"),
        ("$$\n\n", "\n$$\n\n"),
        ("~~~\n~~~", "\n~~~\n\n"),
    ] {
        click_text(h, text, true, marker, target);
    }
    click_text(h, text, false, "后行", "后行");
    h.pass("plain_compare_double_click_underlines_and_fence_markers_uses_same_block_edges");

    open(h, Start::Blank)?;
    h.act("set:online:false");
    let image = "![👩🏽‍💻e\u{301}12345](http://127.0.0.1/图.png)";
    let text = format!("前文\n\n{image}\n\n后文");
    h.text(&text);
    h.key("cmd-alt-/");
    let (x, y) = h.apply(|ed, _, _| {
        let (preview, _) = ed.plain_pages().unwrap();
        let row = preview
            .page
            .rows
            .iter()
            .find(|row| row.logical == 2)
            .unwrap();
        // A byte-for-byte length match does not make a placeholder Markdown.
        assert!(row.projection.text.starts_with("http://"));
        assert_eq!(row.projection.text.len(), image.len());
        let r = preview.screen(row.rect);
        (r.x + f32::from(row.line.x_for_index(6)), r.y + r.h * 0.5)
    });
    check_edit(h, &text, x, y, text.find("![").unwrap());
    click_text(h, &text, true, "e\u{301}", "e\u{301}");
    h.key("cmd-z");
    assert_eq!(h.source(), "");
    h.pass("plain_compare_double_click_generated_placeholder_cannot_split_image_alt_graphemes");

    let text = "## **重点** ###\n\n[链接](https://example.org/资料)\n\n| **名称** | 说明 |\n| --- | --- |\n| 甲 | **备注** |";
    open(h, Start::Text(text.into()))?;
    for (marker, target) in [
        ("## ", "重点"),
        ("###", "** ###"),
        ("https:", "](https:"),
        ("**名称", "名称"),
        ("**备注", "备注"),
    ] {
        click_text(h, text, true, marker, target);
    }
    h.pass("plain_compare_double_click_hidden_inline_syntax_uses_the_nearest_visible_text");

    let text = format!(
        "[短](https://example.org/{})\n- 第一项\n  - 第二项\n  - 第三项\n- 第四项\n> 后文",
        "path/".repeat(36)
    );
    open(h, Start::Text(text.clone()))?;
    for width in [960., 680.] {
        resize(h, width);
        h.key("cmd-down");
        h.key("shift-left");
        assert_eq!(h.selected(), "文");
        h.key("cmd-alt-/");
        let gaps = h.apply(|ed, _, _| {
            let (preview, source) = ed.plain_pages().unwrap();
            let left = |s| preview.screen(preview.page.caret(text.find(s).unwrap()));
            let right = |s| source.screen(source.page.caret(text.find(s).unwrap()));
            if width == 960. {
                assert!(left("第一项").y - left("短").bottom() > 80.);
                [
                    (left("短"), left("第一项").y),
                    (right("第四项"), right("后文").y),
                ]
            } else {
                [
                    (left("短"), right("[短").y),
                    (right("第四项"), left("后文").y),
                ]
            }
        });
        for (before, end) in gaps {
            assert!(end > before.bottom() && end < 700.);
            for y in [(before.bottom() + end) * 0.5, before.bottom()] {
                jump::double_click(h, before.x + 1., y);
                assert!(
                    h.apply(|ed, _, _| ed.plain_pages().is_some()),
                    "{before:?} y={y}"
                );
                h.text("不能写入");
                assert_eq!(h.source(), text);
            }
        }
        h.key("escape");
        assert_eq!(h.selected(), "文");
        h.text("记");
        assert_eq!(h.source(), text.replace("后文", "后记"));
        h.key("cmd-z");
        assert_eq!(h.source(), text);
    }
    h.pass("plain_compare_double_click_alignment_gaps_and_their_edges_keeps_writing_selection");

    let path = home.join("重载后双击标题.md");
    fs::write(&path, "### 预报\n\n今天大雨")?;
    open(h, Start::Path(path.clone()))?;
    h.key("cmd-down");
    h.key("shift-left");
    h.key("shift-left");
    assert_eq!(h.selected(), "大雨");
    h.key("cmd-alt-/");
    let latest = "abc 新文\n\n这里小雪";
    stale::replace_on_disk(h, &path, latest)?;
    let r = h.apply(|ed, _, _| {
        let (_, source) = ed.plain_pages().unwrap();
        let row = &source.page.rows[0];
        assert_eq!(row.projection.text, "### 预报");
        source.screen(row.rect)
    });
    jump::double_click(h, r.x + 1., r.y + r.h * 0.5);
    stale::check_return(h);
    assert_eq!(h.selected(), "小雪");
    assert!(h.apply(|ed, _, _| ed.doc.sel.head < ed.doc.sel.anchor));
    h.text("晴天");
    assert_eq!(h.source(), "abc 新文\n\n这里晴天");
    h.key("cmd-z");
    assert_eq!(h.source(), latest);
    assert_eq!(fs::read(path)?, latest.as_bytes());
    h.pass("plain_compare_double_click_stale_heading_retains_reloaded_reverse_selection");

    let path = home.join("原文图片地址.md");
    let text = "开篇\n\n![图注](窗边.png)\n\n尾段";
    image::RgbaImage::from_pixel(40, 30, image::Rgba([34, 125, 96, 255]))
        .save(home.join("窗边.png"))?;
    fs::write(&path, text)?;
    open(h, Start::Path(path))?;
    click_text(h, text, true, "边.png", "边.png");
    h.pass("plain_compare_double_click_image_address_while_loading_edits_literal_source");
    Ok(())
}
