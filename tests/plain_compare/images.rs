use super::*;
use milktown::{
    layout::{Page, Picture},
    paint::Rect,
};

fn bitmap(page: &Page) -> Option<Rect> {
    page.art
        .iter()
        .find(|art| matches!(art.pic, Picture::Bitmap(_)))
        .map(|art| art.rect)
}

pub(super) fn wait_for(h: &mut Harness, what: &str, ready: impl Fn(&Page) -> bool) {
    let start = Instant::now();
    while !h.apply(|ed, _, _| {
        let page = ed
            .plain_pages()
            .map_or(&ed.page, |(preview, _)| &preview.page);
        ready(page)
    }) {
        assert!(
            start.elapsed() < Duration::from_secs(4),
            "waiting for {what}"
        );
        h.apply(|ed, w, cx| ed.tick(w, cx));
        mac::call("pump", json!({"seconds":0.01}));
        h.draw();
    }
}

// A narrow preview must retain fine detail when expanded back to writing width.
pub(super) fn scanline(h: &mut Harness) -> anyhow::Result<Vec<u8>> {
    let (r, scale) = h.apply(|ed, w, cx| {
        let rect = if let Some((preview, _)) = ed.plain_pages() {
            preview.screen(bitmap(&preview.page).unwrap())
        } else {
            let origin = ed
                .bounds_for_range(0..0, Bounds::default(), w, cx)
                .unwrap()
                .origin;
            let start = ed.page.caret(0);
            bitmap(&ed.page)
                .unwrap()
                .slide(f32::from(origin.x) - start.x, f32::from(origin.y) - start.y)
        };
        (rect, w.scale_factor())
    });
    let shot = h.cx.capture_screenshot(h.win.into())?;
    let y = ((r.y + r.h * 0.5) * scale) as u32;
    Ok(((r.x * scale) as u32..(r.right() * scale) as u32)
        .map(|x| shot.get_pixel(x, y).0[1])
        .collect())
}

pub(super) fn run(h: &mut Harness, home: &Path) -> anyhow::Result<()> {
    let folder = home.join("对照图片");
    fs::create_dir(&folder)?;
    image::RgbaImage::from_fn(840, 420, |x, _| {
        let green = if x % 6 < 3 { 20 } else { 220 };
        image::Rgba([25, green, 83, 255])
    })
    .save(folder.join("岸 边.png"))?;
    let path = folder.join("图集.md");
    let syntax = "![海边](岸%20边.png \"照片\")";
    let text = format!("导言\n\n{syntax}\n\n接下来的段落");
    fs::write(&path, &text)?;
    open(h, Start::Path(path.clone()))?;
    wait_for(h, "writing image", |page| bitmap(page).is_some());
    let original = h.apply(|ed, _, _| bitmap(&ed.page).unwrap());
    let stripes = scanline(h)?;
    // All 280 alternating three-pixel stripes are visible at writing width.
    assert_eq!(
        stripes.chunk_by(|a, b| (*a > 120) == (*b > 120)).count(),
        280
    );
    h.key("cmd-alt-/");
    wait_for(h, "relative image in preview", |page| {
        bitmap(page).is_some()
    });
    let check_image = |h: &mut Harness| {
        h.apply(|ed, _, _| {
            let (preview, source) = ed.plain_pages().unwrap();
            let bitmap = bitmap(&preview.page).expect("a resized image should stay visible");
            let image = preview.screen(bitmap);
            assert!(image.intersects(preview.area));
            assert!(
                image.w <= original.w && (image.w - 2. * image.h).abs() < 0.1,
                "preview {image:?}, writer {original:?}"
            );
            let row = &source.page.rows[2];
            assert_eq!(row.projection.text, syntax);
            if source.area == preview.area {
                assert!(source.screen(row.rect).y >= image.bottom());
            } else {
                assert!((source.screen(row.rect).y - image.y).abs() < 0.1);
            }
            let byte = text.find("接下来").unwrap();
            let next = preview.screen(preview.page.caret(byte));
            assert!(next.y >= image.bottom());
            let markdown = source.screen(source.page.caret(byte));
            if source.area == preview.area {
                assert!(markdown.y >= next.bottom());
            } else {
                assert!((next.y - markdown.y).abs() < 0.1);
            }
            image.w
        })
    };
    let width = check_image(h);
    resize(h, 1260.);
    assert!(check_image(h) > width);
    resize(h, 410.);
    assert!(check_image(h) < width);
    resize(h, 1920.);
    assert_eq!(check_image(h), original.w);
    assert_eq!(scanline(h)?, stripes);
    resize(h, 960.);
    assert_eq!(check_image(h), width);
    h.key("escape");
    assert_eq!(h.apply(|ed, _, _| bitmap(&ed.page)), Some(original));
    assert_eq!(scanline(h)?, stripes);
    assert_eq!(h.source(), text);
    assert_eq!(fs::read_to_string(path)?, text);
    h.pass("plain_compare_relative_picture_fits_its_column_and_survives_exit");

    let file = folder.join("内嵌.png");
    image::RgbaImage::from_pixel(48, 36, image::Rgba([223, 67, 83, 255])).save(&file)?;
    let data = mac::call("data-uri", json!({"path":file}));
    let syntax = format!("![小图]({})", data.as_str().unwrap());
    fs::remove_file(file)?;
    let text = format!("{syntax}\n\n{}", "后续段落\n\n".repeat(40));
    open(h, Start::Text(text.clone()))?;
    h.key("cmd-alt-/");
    let top = h.apply(|ed, _, _| {
        let (_, source) = ed.plain_pages().unwrap();
        source.screen(source.page.rows[0].rect).y
    });
    wait_for(h, "embedded image in draft", |page| bitmap(page).is_some());
    h.apply(|ed, _, _| {
        let (preview, source) = ed.plain_pages().unwrap();
        let image = preview.screen(bitmap(&preview.page).unwrap());
        assert_eq!((image.w, image.h), (48., 36.));
        assert!((top - image.y).abs() < 0.1, "top {top}, image {image:?}");
        assert!((source.screen(source.page.rows[0].rect).y - image.y).abs() < 0.1);
        let last = source.page.rows.iter().rfind(|r| r.logical == 0).unwrap();
        let next = preview.screen(preview.page.caret(syntax.len() + 2));
        assert!(next.y >= source.screen(last.rect).bottom());
        assert!((next.y - source.screen(source.page.caret(syntax.len() + 2)).y).abs() < 0.1);
    });
    selection::drag(h, 0, syntax.len());
    h.key("cmd-c");
    assert_eq!(mac::call("paste", json!({}))["text"], syntax);
    h.key("cmd-alt-/");
    assert_eq!(h.source(), text);
    h.pass("plain_compare_embedded_image_keeps_the_first_line_and_copies_the_complete_uri");

    let body = "长文段落\n\n".repeat(24);
    for (file, missing) in [("岸%20边.png", false), ("找不到的图片.png", true)] {
        let path = folder.join(format!("{file}.md"));
        let syntax = format!("![插图]({file})");
        let text = format!("{body}{syntax}\n\n正在阅读\n\n{body}");
        fs::write(&path, &text)?;
        open(h, Start::Path(path))?;
        h.key("cmd-alt-/");
        let byte = text.find("正在阅读").unwrap();
        let next_y = |h: &mut Harness| {
            h.apply(|ed, _, _| {
                let (preview, source) = ed.plain_pages().unwrap();
                let row = preview.screen(preview.page.caret(byte));
                let markdown = source.screen(source.page.caret(byte));
                assert!((row.y - markdown.y).abs() < 0.1);
                row.y
            })
        };
        let y = next_y(h);
        scroll(h, 210., 250., y - 28.);
        assert!((next_y(h) - 28.).abs() < 0.1);
        let picture = |page: &Page| {
            page.art.iter().find_map(|art| match art.pic {
                Picture::Symbol("photo", _) if missing => Some(art.rect),
                Picture::Bitmap(_) if !missing => Some(art.rect),
                _ => None,
            })
        };
        wait_for(h, file, |page| picture(page).is_some());
        assert!((next_y(h) - 28.).abs() < 0.1);
        resize(h, 1240.);
        assert!((next_y(h) - 28.).abs() < 0.1);
        scroll(h, 840., 250., -420.);
        h.apply(|ed, _, _| {
            let (preview, source) = ed.plain_pages().unwrap();
            let image = preview.screen(picture(&preview.page).unwrap());
            assert!(image.intersects(preview.area));
            let row = source.page.row_at(body.len()).unwrap();
            assert_eq!(row.projection.text, syntax);
            assert!((source.screen(row.rect).y - image.y).abs() < 0.1);
            assert!(image.bottom() <= preview.screen(preview.page.caret(byte)).y);
        });
        assert!((next_y(h) - 448.).abs() < 0.1);
        h.key("escape");
        assert_eq!(h.source(), text);
    }
    h.pass("plain_compare_scrolled_paragraph_stays_put_on_image_success_failure_and_resize");

    let path = folder.join("长路径.md");
    let text = format!(
        "![示例中的待核对图片]({}.png)\n\n{body}",
        "沿海风景".repeat(12)
    );
    fs::write(&path, &text)?;
    open(h, Start::Path(path))?;
    h.key("cmd-alt-/");
    wait_for(h, "missing image", |page| {
        page.art
            .iter()
            .any(|art| matches!(art.pic, Picture::Symbol("photo", _)))
    });
    let last_line = |h: &mut Harness| {
        h.apply(|ed, _, _| {
            let (preview, _) = ed.plain_pages().unwrap();
            let row = preview.page.rows.iter().rfind(|r| r.logical == 0).unwrap();
            preview.screen(row.rect).y
        })
    };
    let y = last_line(h);
    scroll(h, 210., 250., y - 28.);
    assert!((last_line(h) - 28.).abs() < 0.1);
    resize(h, 961.);
    let y = last_line(h);
    assert!((y - 28.).abs() < 0.1, "last line of missing image y={y}");
    h.key("escape");
    assert_eq!(h.source(), text);
    h.pass("plain_compare_wrapped_missing_image_keeps_the_current_line_after_resize");
    Ok(())
}
