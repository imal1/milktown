//! Playback and offline previews through the GPUI document window.
use super::{Bounds, EntityInputHandler, Harness, mac};
use milktown::{
    export,
    paint::Rect,
    player::{Captions, Clip, Player},
    settings::Prefs,
    theme::Theme,
};
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    path::Path,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

pub(super) fn exercise(parent: &mut Harness, home: &Path) -> anyhow::Result<()> {
    let mut h = Harness::new();
    h.act("set:locale:English");
    h.act("set:autoSave:false");
    let text = "Opening\n\n<iframe src=\"#notes\"></iframe>\n\n# Notes\n\nEnd";
    h.text(text);
    h.key("cmd-up");
    let frame = clip(&mut h, 0);
    h.click(frame.x + frame.w / 2., frame.y + frame.h / 2., false);
    assert_eq!(
        h.apply(|ed, _, _| ed.doc.cursor()),
        text.find("Notes").unwrap()
    );
    assert_eq!(h.source(), text);
    h.pass("iframe_title_opens_the_linked_heading_without_editing_html");
    let frame = h.apply(|ed, _, _| ed.page.clips[0].0.clone());
    assert!(Player::open(&frame, None, None, false, true).is_none());

    let root = home.canonicalize()?.join("播放器");
    fs::create_dir(&root)?;
    subtitles(&mut h, &root)?;
    let movie = playback(&mut h, &root)?;
    unavailable(&mut h, &root)?;
    remote_media_and_image_limits(&mut h, &movie)?;
    offscreen_export_and_copy_html(&mut h, &root)?;
    parent.checks.extend(h.checks);
    Ok(())
}

fn clip(h: &mut Harness, index: usize) -> Rect {
    h.apply(|ed, w, cx| {
        let origin = ed
            .bounds_for_range(0..0, Bounds::default(), w, cx)
            .unwrap()
            .origin;
        let first = ed.page.caret(0);
        ed.page.clips[index]
            .1
            .slide(f32::from(origin.x) - first.x, f32::from(origin.y) - first.y)
    })
}

fn subtitles(h: &mut Harness, root: &Path) -> anyhow::Result<()> {
    let doc = root.join("字幕.md");
    let markup = concat!(
        "<video src='//example.invalid/clip.mp4'>",
        "<track src='notes.vtt' kind='unknown'><track src=''>",
        "<track src='//example.invalid/captions.vtt' srclang='es'>",
        "<track src='第一幕.srt' kind='captions' default>",
        "</video>"
    );
    let clip = Clip::parse(markup, 0).unwrap();
    assert_eq!(clip.url, "https://example.invalid/clip.mp4");
    assert_eq!(clip.tracks.len(), 2);
    assert_eq!(clip.tracks[0].src, "https://example.invalid/captions.vtt");
    assert_eq!(clip.tracks[0].title(), "es");
    assert_eq!(clip.tracks[1].title(), "第一幕.srt");
    let path = root.join("第一幕.srt");
    fs::write(
        &path,
        concat!(
            "\u{feff}\r\n\r\n00:00:00:00,000 --> 00:00:10,000\nwrong timestamp\n\n",
            "00:00:00,000 --> 00:00:02,000\n<b></b>\n\n",
            "1\n00:00:00,000 --> 00:00:02,000\n甲<br/>乙\n\n",
            "2\n00:00:01,000 --> 00:00:03,000\n2 < 3\n"
        ),
    )?;
    let mut captions = Captions::default();
    captions.select(&clip.tracks, Some(1), Some(&doc), None, false, 1.);
    assert_eq!(captions.text(), "甲\n乙\n2 < 3");
    captions.update(2.);
    assert_eq!(captions.text(), "2 < 3");
    captions.update(3.);
    assert_eq!(captions.text(), "");
    captions.update(0.5);
    assert_eq!(captions.text(), "甲\n乙");
    h.pass("subtitles_skip_malformed_tracks_and_preserve_plain_text_across_overlapping_cues");

    let long = "x".repeat(4096);
    let cue = "00:00.000 --> 00:02.000";
    fs::write(
        &path,
        format!(
            "{cue}\n{long}\nextra\n\n{cue}\n{long}\n\n{cue}\nomitted\n\n00:02.000 --> 00:03.000\n恢复"
        ),
    )?;
    captions.select(&clip.tracks, Some(1), Some(&doc), None, false, 1.);
    assert_eq!(captions.text(), format!("{long}\n{long}"));
    captions.update(2.);
    assert_eq!(captions.text(), "恢复");
    fs::write(&path, [0xff, 0xfe])?;
    captions.select(&clip.tracks, Some(1), Some(&doc), None, false, 1.);
    assert!(captions.failed && captions.text().is_empty() && !captions.loading());
    h.pass("subtitle_length_limits_and_invalid_utf8_never_leave_the_previous_cue_visible");
    Ok(())
}

fn unavailable(h: &mut Harness, root: &Path) -> anyhow::Result<()> {
    for malformed in ["<video src='incomplete.mp4", "<audio src='  '/>"] {
        assert!(Clip::parse(malformed, 0).is_none());
    }
    let missing = root.join("未录制.aac");
    let text = format!(
        "Introduction\n\n<audio src=\"{}\"></audio>\n\nEnd",
        missing.display()
    );
    h.key("cmd-a");
    h.text(&text);
    h.key("cmd-up");
    let sound = clip(h, 0);
    assert_eq!(Clip::file_type(&missing), Some("audio"));
    h.click(sound.x + 20., sound.y + sound.h / 2., false);
    assert_eq!(
        h.apply(|ed, _, _| ed.visible_notice().map(str::to_owned))
            .as_deref(),
        Some("Cannot open the media file")
    );
    assert_eq!(h.source(), text);
    assert!(!missing.exists());
    h.pass("missing_local_audio_displays_an_error_and_preserves_the_document");
    Ok(())
}

fn pixels(h: &mut Harness, r: Rect) -> image::RgbaImage {
    let scale = h.apply(|_, w, _| w.scale_factor());
    let shot = h.cx.capture_screenshot(h.win.into()).unwrap();
    image::imageops::crop_imm(
        &shot,
        (r.x * scale) as u32,
        (r.y * scale) as u32,
        (r.w * scale) as u32,
        (r.h * scale) as u32,
    )
    .to_image()
}

fn wait_for(h: &mut Harness, what: &str, mut ready: impl FnMut(&mut Harness) -> bool) {
    let start = Instant::now();
    while !ready(h) {
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "waiting for {what}"
        );
        mac::call("pump", json!({"seconds":0.015}));
        h.apply(|ed, w, cx| ed.tick(w, cx));
        h.draw();
    }
}

fn wait_job(id: u64, what: &str) -> Value {
    let start = Instant::now();
    loop {
        if let Some(v) = mac::take(id) {
            return v;
        }
        assert!(
            start.elapsed() < Duration::from_secs(15),
            "waiting for {what}"
        );
        mac::call("pump", json!({"seconds":0.015}));
    }
}

fn playback(h: &mut Harness, root: &Path) -> anyhow::Result<std::path::PathBuf> {
    let movie = root.join("静音.mp4");
    // Always create a movie with no audio track before clicking the unmuted play button.
    let result = std::process::Command::new("xcrun")
        .args(["swift", "-O", "tools/test_clip.swift"])
        .arg(&movie)
        .arg("--large")
        .output()?;
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let long = "One line with enough words to wrap across this small video. ".repeat(6);
    fs::write(
        root.join("字幕.vtt"),
        format!("WEBVTT\n\n00:00.000 --> 00:08.000\n{long}"),
    )?;
    let spacer = "\n\nspacer".repeat(30);
    let text = format!(
        "Opening\n\n<video src='{0}' width='240'><track src='{1}' srclang='en' default><track src='missing.vtt'></video>\n\n<video src='{0}' width='240'></video>{spacer}\n\n<video src='{0}' width='240'></video>\n\nEnd",
        movie.display(),
        root.join("字幕.vtt").display()
    );
    h.key("cmd-a");
    h.text(&text);
    h.key("cmd-up");
    let video = clip(h, 0);
    let strip = Rect::new(video.x, video.y + 24., video.w, 2.);
    h.click(video.x + video.w / 2., video.y + 64., false);
    assert!(h.apply(|ed, _, _| ed.visible_notice() != Some("Cannot open the media file")));
    wait_for(h, "decoded color bars", |h| {
        let line = pixels(h, strip);
        let left = line.get_pixel(line.width() / 5, 0);
        let right = line.get_pixel(line.width() * 4 / 5, 0);
        (0..3).any(|i| left[i].abs_diff(right[i]) > 100)
    });
    let y = video.bottom() - 18.;
    h.click(video.x + 20., y, false);
    let volume = Rect::new(video.right() - 63., y - 13., 25., 26.);
    let speaker = pixels(h, volume);
    h.click(video.right() - 49., y, false);
    assert!(pixels(h, volume) != speaker, "mute icon");
    h.click(video.right() - 49., y, false);
    assert!(pixels(h, volume) == speaker, "unmute icon");
    // Switch to the missing subtitle track through the real CC popup menu.
    h.click(video.right() - 80., y, false);
    h.key("down");
    h.key("down");
    h.key("enter");
    h.draw();
    // Seek to the end while paused, wait for the position to settle, then resume from zero.
    h.click(video.x + 136.8, y, false);
    let end = Rect::new(video.x + 135., y - 1., 2., 2.);
    wait_for(h, "seek handle at the end", |h| {
        pixels(h, end)
            .pixels()
            .any(|p| p[0] > 210 && p[1] > 210 && p[2] > 210)
    });
    h.click(video.x + 20., y, false);
    // Switching to a second clip releases the previous player, and editing away removes it.
    let second = clip(h, 1);
    h.click(second.x + second.w / 2., second.y + 64., false);
    h.draw();
    assert_eq!(h.source(), text);
    h.key("cmd-a");
    h.text("Cleared after playback");
    h.draw();
    assert_eq!(h.source(), "Cleared after playback");
    assert!(h.apply(|ed, _, _| ed.page.clips.is_empty()));
    h.pass("play_pause_and_mute_a_silent_large_movie_inside_the_document");
    Ok(movie)
}

fn remote_media_and_image_limits(h: &mut Harness, movie: &Path) -> anyhow::Result<()> {
    let listener = TcpListener::bind(("127.0.0.1", 0))?;
    let port = listener.local_addr()?.port();
    listener.set_nonblocking(true)?;
    let (stop, done) = mpsc::channel::<()>();
    let (requested, request) = mpsc::channel();
    let (release, paused) = mpsc::channel();
    let server = thread::spawn(move || {
        let chunk_data = vec![b'a'; 32 * 1024];
        while done.recv_timeout(Duration::from_millis(2)) == Err(mpsc::RecvTimeoutError::Timeout) {
            let (mut stream, _) = match listener.accept() {
                Ok(pair) => pair,
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => continue,
                Err(_) => break,
            };
            let _ = stream.set_nonblocking(false);
            let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
            let mut reader = BufReader::new(&stream);
            let mut request = String::new();
            if reader.read_line(&mut request).is_err() {
                continue;
            }
            let path = request.split_whitespace().nth(1).unwrap_or("/");
            for line in reader.lines() {
                match line {
                    Ok(l) if l.is_empty() => break,
                    Ok(_) => continue,
                    Err(_) => break,
                }
            }
            match path {
                "/redirect" => {
                    let _ = write!(
                        stream,
                        "HTTP/1.1 302 Found\r\nLocation: http://user@127.0.0.1:{port}/blocked.png\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                    );
                }
                "/blocked.png" => panic!("followed a redirect with user information"),
                "/huge.vtt" => {
                    let _ = stream.write_all(
                        b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nContent-Type: text/vtt\r\nConnection: close\r\n\r\n",
                    );
                    for _ in 0..65 {
                        if stream.write_all(b"8000\r\n").is_err()
                            || stream.write_all(&chunk_data).is_err()
                            || stream.write_all(b"\r\n").is_err()
                        {
                            break;
                        }
                    }
                    let _ = stream.write_all(b"0\r\n\r\n");
                }
                "/slow.vtt" => {
                    requested.send(()).unwrap();
                    paused.recv_timeout(Duration::from_secs(12)).unwrap();
                    let body = b"WEBVTT\n\n00:00.000 --> 00:10.000\nOnline caption\nSecond line\n";
                    let header = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nContent-Type: text/vtt\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = stream.write_all(header.as_bytes());
                    let _ = stream.write_all(body);
                }
                _ => {
                    let _ = stream.write_all(
                        b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                    );
                }
            }
        }
    });
    let base = format!("http://127.0.0.1:{port}");
    let bad_redirect = wait_job(
        mac::start(None, "image", json!({"url": format!("{base}/redirect")})),
        "redirect rejection",
    );
    assert_eq!(bad_redirect["error"], "HTTP 302");
    let too_large = wait_job(
        mac::start(
            None,
            "image",
            json!({"url": format!("{base}/huge.vtt"), "kind": "text-track"}),
        ),
        "stream size limit",
    );
    assert_eq!(too_large["error"], "Image too large");
    assert!(
        mac::call(
            "play-open",
            json!({"url": "ftp://example.invalid/a.mp4", "video": true, "muted": true})
        )
        .is_null()
    );

    h.act("set:online:true");
    let slow_doc = format!(
        "Opening\n\n<video src='{}' width='240'><track src='{base}/slow.vtt' srclang='en' default></video>\n\nEnd",
        movie.display()
    );
    h.key("cmd-a");
    h.text(&slow_doc);
    h.key("cmd-up");
    let video = clip(h, 0);
    h.click(video.x + video.w / 2., video.y + 64., false);
    h.draw();
    wait_for(h, "subtitle request", |_| request.try_recv().is_ok());
    // Only the two-line cue draws white letters above the single loading line.
    let upper = Rect::new(video.x + 20., video.bottom() - 81., video.w - 40., 17.);
    let has_caption = |h: &mut Harness| {
        pixels(h, upper)
            .pixels()
            .any(|p| p[0] > 220 && p[1] > 220 && p[2] > 220)
    };
    wait_for(h, "video frame before subtitles", |h| !has_caption(h));
    release.send(())?;
    wait_for(h, "downloaded two-line subtitle", has_caption);
    assert_eq!(h.source(), slow_doc);

    let broken_doc =
        format!("Opening\n\n<video src='{base}/broken.mp4' width='240'></video>\n\nEnd");
    h.key("cmd-a");
    h.text(&broken_doc);
    h.key("cmd-up");
    let broken_clip = h.apply(|ed, _, _| ed.page.clips[0].0.clone());
    let video = clip(h, 0);
    h.click(video.x + video.w / 2., video.y + 64., false);
    let mut direct = Player::open(&broken_clip, None, None, true, true).unwrap();
    wait_for(h, "failed remote media", |h| {
        h.apply(|_, w, _| direct.tick(w));
        direct.error.is_some()
    });
    h.apply(|_, w, _| direct.release(w));
    h.draw();
    h.act("set:online:false");

    let _ = stop.send(());
    server.join().expect("loopback media server");
    h.pass("remote_image_limits_and_remote_media_loading_or_error_states");
    Ok(())
}

fn offscreen_export_and_copy_html(h: &mut Harness, root: &Path) -> anyhow::Result<()> {
    h.key("cmd-a");
    h.text("# Heading\n\n$x^2$");
    h.key("cmd-a");
    mac::clipboard("before-copy-html", None);
    h.act("copy-html");
    wait_for(h, "copy-html svg result", |_| {
        mac::call("paste", json!({}))["text"]
            .as_str()
            .is_some_and(|s| s.contains("<svg"))
    });
    let copied = mac::call("paste", json!({}))["text"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    assert!(
        copied.contains("<h1") && copied.contains("<svg"),
        "{copied}"
    );

    let mut prefs = Prefs::default();
    prefs.set("online", false);
    prefs.set("appendHead", "<title>Custom Export Title</title>");
    let theme = Theme::from_prefs(&prefs, false);
    let out_html = root.join("custom-title.html");
    let v = wait_job(
        mac::start(
            None,
            "export",
            export::make_request(
                "# Body",
                &prefs,
                &theme,
                None,
                Some(&out_html),
                "html",
                "Default",
            ),
        ),
        "custom html title export",
    );
    assert!(v["error"].is_null(), "{v}");
    assert!(fs::read_to_string(&out_html)?.contains("<title>Custom Export Title</title>"));

    let bad_dest = root.join("no-such-dir/out.html");
    let v = wait_job(
        mac::start(
            None,
            "export",
            export::make_request(
                "# Body",
                &prefs,
                &theme,
                None,
                Some(&bad_dest),
                "html",
                "Default",
            ),
        ),
        "unwritable export failure",
    );
    assert!(v["error"].is_string() && !bad_dest.exists(), "{v}");

    let v = wait_job(
        mac::start(
            None,
            "render",
            json!({
                "source": "<div style='width:19000px;height:20px'>wide</div>",
                "kind": "html",
                "width": 20000,
                "fg": "#222222",
                "bg": "#ffffff",
                "css": theme.css(),
                "dark": false,
                "size": 16
            }),
        ),
        "oversized drawing area failure",
    );
    assert!(
        v["error"]
            .as_str()
            .is_some_and(|e| e.contains("drawing area")),
        "{v}"
    );

    let v = wait_job(
        mac::start(None, "unknown-op", json!({})),
        "unknown system action",
    );
    assert_eq!(v["error"], "Unknown system action");
    h.pass("offscreen_copy_html_custom_title_and_error_guards");
    Ok(())
}
