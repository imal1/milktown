use super::*;
use milktown::layout::{Page, Picture};
use std::sync::atomic::{AtomicUsize, Ordering};

fn pictures(page: &Page) -> (usize, usize) {
    let mut images = 0;
    let mut placeholders = 0;
    for art in &page.art {
        match art.pic {
            Picture::Bitmap(_) => images += 1,
            Picture::Symbol("photo", _) => placeholders += 1,
            _ => (),
        }
    }
    (images, placeholders)
}

fn settle(h: &mut Harness) {
    for _ in 0..6 {
        h.apply(|ed, w, cx| ed.tick(w, cx));
        mac::call("pump", json!({"seconds":0.02}));
        h.draw();
    }
}

pub(super) fn run(
    h: &mut Harness,
    home: &Path,
    base: &str,
    requests: &AtomicUsize,
    release: &std::sync::mpsc::Sender<()>,
) -> anyhow::Result<()> {
    let loaded = format!("![海边]({base}/valid.png)");
    let missing = format!("![缺图]({base}/missing)");
    let text = format!(
        "导言\n\n{loaded}\n\n{missing}\n\n{}",
        "图后正文\n\n".repeat(40)
    );
    open(h, Start::Text(text.clone()))?;
    h.act("set:online:true");
    images::wait_for(h, "writer image and 404", |page| pictures(page) == (1, 1));
    settle(h);
    let baseline = requests.load(Ordering::Relaxed);
    assert!(baseline >= 2);
    let pixels = images::scanline(h)?;
    assert!(pixels.iter().all(|&green| green < 100));

    h.key("cmd-alt-/");
    h.apply(|ed, _, _| {
        let (preview, source) = ed.plain_pages().unwrap();
        assert_eq!(pictures(&preview.page), (1, 1));
        assert_eq!(source.page.rows[2].projection.text, loaded);
        assert_eq!(source.page.rows[4].projection.text, missing);
    });
    assert_eq!(images::scanline(h)?, pixels);
    h.key("escape");
    settle(h);
    assert_eq!(requests.load(Ordering::Relaxed), baseline);
    assert_eq!(images::scanline(h)?, pixels);
    assert_eq!(h.source(), text);
    h.pass("plain_compare_reuses_the_writer_bitmap_and_keeps_the_unavailable_link");

    h.key("cmd-alt-/");
    scroll(h, 762., 230., 820.);
    h.apply(|ed, _, _| {
        let (preview, source) = ed.plain_pages().unwrap();
        assert!(source.screen(source.page.rows[2].rect).bottom() < source.area.y);
        assert_eq!(pictures(&preview.page), (1, 1));
    });
    resize(h, 670.);
    scroll(h, 220., 250., -1600.);
    for width in [670., 1280., 510.] {
        resize(h, width);
        settle(h);
        assert_eq!(requests.load(Ordering::Relaxed), baseline);
        assert_eq!(images::scanline(h)?, pixels);
    }
    h.key("cmd-alt-/");
    settle(h);
    assert_eq!(
        requests.load(Ordering::Relaxed),
        baseline,
        "return at new width"
    );
    assert_eq!(images::scanline(h)?, pixels);
    assert_eq!(h.source(), text);
    h.pass("plain_compare_scrolling_and_exiting_at_a_new_width_do_not_fetch_images_again");

    let text = format!("# 目录\n\n{loaded}\n\n{loaded}\n\n后文");
    open(h, Start::Text(text.clone()))?;
    h.act("outline");
    resize(h, 1460.);
    h.act("set:online:true");
    images::wait_for(h, "two references to one URL", |page| {
        pictures(page) == (2, 0)
    });
    settle(h);
    let baseline = requests.load(Ordering::Relaxed);
    h.key("cmd-alt-/");
    h.act("zoom-in");
    h.apply(|ed, _, _| {
        let (preview, source) = ed.plain_pages().unwrap();
        assert_eq!(pictures(&preview.page), (2, 0));
        for line in [2, 4] {
            assert_eq!(source.page.rows[line].projection.text, loaded);
        }
    });
    h.key("escape");
    settle(h);
    assert_eq!(
        requests.load(Ordering::Relaxed),
        baseline,
        "return after zoom"
    );
    assert_eq!(h.apply(|ed, _, _| pictures(&ed.page)), (2, 0));
    h.key("cmd-alt-/");
    resize(h, 700.);
    h.act("zoom-out");
    h.key("escape");
    settle(h);
    assert_eq!(
        requests.load(Ordering::Relaxed),
        baseline,
        "return with sidebar"
    );
    assert_eq!(h.apply(|ed, _, _| pictures(&ed.page)), (2, 0));
    // Back in the writer a new layout must still follow its ordinary policy.
    resize(h, 865.);
    settle(h);
    assert!(requests.load(Ordering::Relaxed) > baseline);
    assert_eq!(h.apply(|ed, _, _| pictures(&ed.page)), (2, 0));
    assert_eq!(h.source(), text);
    h.pass("plain_compare_zoom_preserves_repeated_images_and_normal_writer_resize_with_sidebar");

    let path = home.join("网络图片.md");
    let pending = format!("![未就绪]({base}/pending.png)");
    let text = format!("原稿\n\n{pending}\n\n后文");
    fs::write(&path, &text)?;
    open(h, Start::Path(path.clone()))?;
    let before = requests.load(Ordering::Relaxed);
    h.act("set:online:true");
    let wait_for_request = |h: &mut Harness, before| {
        let deadline = Instant::now() + Duration::from_secs(4);
        while requests.load(Ordering::Relaxed) == before {
            assert!(
                Instant::now() < deadline,
                "writer request never reached the server"
            );
            settle(h);
        }
        assert_eq!(requests.load(Ordering::Relaxed), before + 1);
    };
    wait_for_request(h, before);
    let baseline = requests.load(Ordering::Relaxed);
    h.key("cmd-alt-/");
    let placeholder = |h: &mut Harness| {
        h.apply(|ed, _, _| {
            let (preview, source) = ed.plain_pages().unwrap();
            assert_eq!(pictures(&preview.page), (0, 1));
            assert_eq!(source.page.rows[2].projection.text, pending);
        });
    };
    placeholder(h);
    release.send(())?;
    settle(h);
    resize(h, 680.);
    settle(h);
    placeholder(h);
    h.key("escape");
    assert_eq!(h.apply(|ed, _, _| pictures(&ed.page)), (1, 0));
    assert_eq!(images::scanline(h)?, pixels);
    settle(h);
    assert_eq!(requests.load(Ordering::Relaxed), baseline);
    h.key("cmd-alt-/");
    assert_eq!(images::scanline(h)?, pixels);
    h.key("escape");
    assert_eq!(h.source(), text);
    h.pass("plain_compare_writer_download_finishes_without_changing_the_open_snapshot");

    // A reload drops the writer's images even when the new file references
    // the same URL. Only the old comparison can keep showing the old bitmap.
    h.key("cmd-alt-/");
    let replacement = format!("重载后的文稿\n\n{pending}\n\n新正文");
    stale::replace_on_disk(h, &path, &replacement)?;
    settle(h);
    for width in [1120., 680.] {
        resize(h, width);
        assert_eq!(images::scanline(h)?, pixels);
        h.apply(|ed, _, _| {
            let (_, source) = ed.plain_pages().unwrap();
            assert_eq!(source.page.rows[0].projection.text, "原稿");
            assert_eq!(source.page.rows[2].projection.text, pending);
        });
    }
    assert_eq!(requests.load(Ordering::Relaxed), baseline);
    h.key("escape");
    stale::check_return(h);
    assert_eq!(h.source(), replacement);
    wait_for_request(h, baseline);
    let baseline = requests.load(Ordering::Relaxed);
    h.key("cmd-alt-/");
    resize(h, 930.);
    placeholder(h);
    h.apply(|ed, _, _| {
        let (_, source) = ed.plain_pages().unwrap();
        assert_eq!(source.page.rows[0].projection.text, "重载后的文稿");
    });
    h.key("escape");
    release.send(())?;
    images::wait_for(h, "reloaded writer download", |page| {
        pictures(page) == (1, 0)
    });
    settle(h);
    assert_eq!(requests.load(Ordering::Relaxed), baseline);
    assert_eq!(images::scanline(h)?, pixels);
    assert_eq!(fs::read_to_string(&path)?, replacement);
    h.pass(
        "plain_compare_reload_keeps_only_the_old_snapshot_image_and_preserves_the_new_writer_job",
    );

    // The writer may still have a request for another width in flight when
    // the reader returns to a width at which the picture is already visible.
    resize(h, 560.);
    wait_for_request(h, baseline);
    resize(h, 930.);
    assert_eq!(images::scanline(h)?, pixels);
    let baseline = requests.load(Ordering::Relaxed);
    h.key("cmd-alt-/");
    h.apply(|ed, _, _| {
        let (preview, _) = ed.plain_pages().unwrap();
        assert_eq!(pictures(&preview.page), (1, 0));
    });
    release.send(())?;
    settle(h);
    resize(h, 1280.);
    assert_eq!(images::scanline(h)?, pixels);
    h.key("escape");
    settle(h);
    assert_eq!(images::scanline(h)?, pixels);
    assert_eq!(requests.load(Ordering::Relaxed), baseline);
    h.pass("plain_compare_keeps_the_visible_image_while_another_width_is_loading");
    Ok(())
}
