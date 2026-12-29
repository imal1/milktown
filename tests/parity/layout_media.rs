use super::{Harness, wait_for};
use milktown::layout::{Page, Picture};
use milktown::paint::Rect;
use std::path::Path;

fn pictures(page: &Page) -> impl Iterator<Item = Rect> + '_ {
    page.art
        .iter()
        .filter_map(|a| matches!(a.pic, Picture::Bitmap(_)).then_some(a.rect))
}

pub(super) fn exercise(h: &mut Harness, home: &Path) -> anyhow::Result<()> {
    let file = home.join("poster.png");
    let ink = image::Rgba([25, 180, 75, 255]);
    image::RgbaImage::from_pixel(320, 120, ink).save(&file)?;
    let path = file.to_str().unwrap();
    let source = format!(
        "Start\n\nInline illustration ![poster]({path}) afterword\n\n<video src=\"clip.mp4\" width=\"240\" height=\"180\" poster=\"{path}\"></video>\n\n<audio src=\"clip.mp3\"></audio>\n\nEnd"
    );
    h.act("set:width:300");
    h.key("cmd-a");
    h.text(&source);
    h.key("cmd-up");
    wait_for(h, "inline image and poster", |ed| {
        pictures(&ed.page).count() == 2
    });
    let shot = h.cx.capture_screenshot(h.win.into())?;
    h.apply(|ed, w, _| {
        let mut images = pictures(&ed.page);
        let inline = images.next().unwrap();
        let poster = images.next().unwrap();
        let [(movie, video), (sound, audio)] = ed.page.clips.as_slice() else {
            panic!("expected a video and an audio player");
        };
        assert_eq!((movie.tag, sound.tag), ("video", "audio"));
        assert_eq!((audio.w, audio.h), (240., 42.));
        assert!(video.bottom() <= audio.y);
        assert!((poster.x + poster.w / 2. - video.x - video.w / 2.).abs() < 0.1);
        assert!((poster.y + poster.h / 2. - video.y - 90.).abs() < 0.1);
        assert!(inline.y > ed.page.caret(source.find("Inline").unwrap()).y);
        assert!(inline.bottom() <= ed.page.caret(source.find("after").unwrap()).y);
        for r in [inline, poster] {
            assert!((r.w - r.h * 8. / 3.).abs() < 0.1);
            let x = ((r.x + r.w * 0.25) * w.scale_factor()) as u32;
            let y = ((30. + r.y + r.h * 0.5) * w.scale_factor()) as u32;
            assert_eq!(shot.get_pixel(x, y), &ink, "{r:?}");
        }
    });
    collapsed_tiles(h)?;
    h.key("cmd-/");
    h.apply(|ed, _, _| {
        assert!(ed.page.clips.is_empty());
        for (n, line) in source.lines().enumerate() {
            let visible: String = ed
                .page
                .rows
                .iter()
                .filter(|row| row.logical == n)
                .map(|row| row.projection.text.as_str())
                .collect();
            assert_eq!(visible, line);
        }
    });
    h.key("cmd-/");
    h.act("set:width:0");
    assert_eq!(h.source(), source);
    h.pass("inline_picture_wraps_intact_and_media_players_keep_poster_aspect_and_html_source");
    diagrams(h);
    player_only(h);
    Ok(())
}

fn diagrams(h: &mut Harness) {
    let code = "word ".repeat(48);
    let text = format!(
        "Start\n\n```mermaid\nflowchart TD\nA --> B\n```\n\n```mermaid\nnot-a-diagram\n```\n\n```text\n{code}\n```\n\nEnd"
    );
    h.act("set:diagrams:false");
    h.act("set:codeWrap:false");
    h.key("cmd-a");
    h.text(&text);
    h.key("cmd-up");
    let visible =
        |page: &Page, expected: &str| page.rows.iter().any(|r| r.projection.text == expected);
    h.apply(|ed, _, _| {
        assert!(visible(&ed.page, "A --> B"));
        assert!(visible(&ed.page, &code));
        assert_eq!(pictures(&ed.page).count(), 0);
    });
    h.act("set:codeWrap:true");
    h.act("set:diagramAlign:right");
    h.act("set:diagrams:true");
    wait_for(h, "Mermaid picture and parse error", |ed| {
        pictures(&ed.page).count() == 1
            && ed.page.art.iter().any(|a| {
                matches!(
                    &a.pic, Picture::Text(s, ..) if s.contains("not-a-diagram")
                )
            })
    });
    h.apply(|ed, _, _| {
        let page = &ed.page;
        let image = pictures(page).next().unwrap();
        assert!(image.w < page.width / 2.);
        assert!((image.right() - (page.width - page.first_x)).abs() < 0.1);
        assert!(!visible(page, "A --> B"));
        assert!(visible(page, "not-a-diagram"));
        assert!(!visible(page, &code));
    });
    h.act("set:diagramAlign:center");
    assert_eq!(h.source(), text);
    h.pass("right_aligned_mermaid_keeps_invalid_fence_visible_and_honors_code_wrapping");
}

fn player_only(h: &mut Harness) {
    use gpui::{EntityInputHandler, point, px};
    let text = "<audio src=\"notes.mp3\"></audio>";
    h.key("cmd-a");
    h.text(text);
    h.key("cmd-up");
    h.act("readonly");
    h.apply(|ed, w, cx| {
        assert_eq!(ed.page.clips.len(), 1);
        assert!(ed.page.rows.is_empty());
        assert_eq!(
            ed.character_index_for_point(point(px(430.), px(94.)), w, cx),
            Some(0)
        );
    });
    h.key("down");
    h.text("blocked");
    assert_eq!(h.source(), text);
    h.act("readonly");
    h.text("Notes\n\n");
    assert_eq!(h.source(), format!("Notes\n\n{text}"));
    h.key("cmd-z");
    assert_eq!(h.source(), text);
    h.pass("read_only_audio_only_page_retains_a_safe_input_target_for_return_to_writing");
}

fn collapsed_tiles(h: &mut Harness) -> anyhow::Result<()> {
    use gpui::{
        AppContext, Context, IntoElement, Render, RenderImage, Styled, Window, canvas, px, size,
    };
    use milktown::paint::Brush;
    use std::sync::Arc;
    struct Tiles(Arc<RenderImage>, f32);
    impl Render for Tiles {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let poster = self.0.clone();
            let inset = self.1;
            canvas(
                |_, _, _| (),
                move |bounds, _, w, cx| {
                    let mut brush = Brush { w, cx };
                    brush.fill(bounds.into(), 0xffffff);
                    let area = Rect::new(5., 5., 30., 30.).inset(inset);
                    brush.alpha(area, 0xff0000, 180);
                    brush.stroke(area.slide(40., 0.), 5., 0x0000ff, 0x222222, 2.);
                    brush.image(area.slide(80., 0.), poster);
                },
            )
            .size_full()
        }
    }
    let image = h.apply(|ed, _, _| {
        ed.page
            .art
            .iter()
            .find_map(|art| match &art.pic {
                Picture::Bitmap(image) => Some(image.clone()),
                _ => None,
            })
            .unwrap()
    });
    let tiles = h.cx.open_window(size(px(120.), px(40.)), |_, app| {
        app.new(|_| Tiles(image, 0.))
    })?;
    for inset in [0., 15., 0.] {
        tiles.update(&mut h.cx, |tiles, _, cx| {
            tiles.1 = inset;
            cx.notify()
        })?;
        h.cx.run_until_parked();
        let shot = h.cx.capture_screenshot(tiles.into())?;
        for n in 0..3 {
            let pixel = shot.get_pixel((2 * n + 1) * shot.width() / 6, shot.height() / 2);
            assert_eq!(pixel.0 == [255; 4], inset != 0., "tile {n} inset {inset}");
        }
    }
    tiles.update(&mut h.cx, |_, w, _| w.remove_window())?;
    h.pass("collapsed_highlights_borders_and_poster_tiles_leave_no_marks_on_the_page");
    Ok(())
}
