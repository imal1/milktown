//! Run the real editor and NSURLSession against a local release feed.
use super::{Harness, mac};
use milktown::update;
use serde_json::{Value, json};
use std::{
    env, fs,
    io::{BufRead, BufReader, Write},
    net::{TcpListener, TcpStream},
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, Instant},
};

#[path = "updates_bundle.rs"]
mod bundle;
#[path = "updates_download.rs"]
mod download;
#[path = "updates_ready.rs"]
mod ready;
#[path = "updates_transport.rs"]
mod transport;

const TIMEOUT: Duration = Duration::from_secs(10);

pub(super) fn exercise(parent: &mut Harness, home: &Path) -> anyhow::Result<()> {
    for mode in ["editor", "standalone"] {
        let root = home.join(format!("update-{mode}"));
        fs::create_dir(&root)?;
        let status = Command::new(env::current_exe()?)
            .args(["--update-fixtures", mode])
            .env("BB_THREAD_STORAGE", &root)
            .env("TMPDIR", &root)
            .status()?;
        anyhow::ensure!(status.success(), "Update checks exited with {status}");
        let names: Vec<String> = serde_json::from_slice(&fs::read(root.join("updates.json"))?)?;
        assert!(!names.is_empty());
        parent.checks.extend(names);
        if mode == "editor" {
            bundle::after_exit(parent, &root)?;
        }
    }
    Ok(())
}

pub(crate) fn child(home: &Path) -> anyhow::Result<()> {
    let mode = env::args().nth(2).unwrap_or_default();
    if mode == "location" {
        println!("{}", serde_json::to_string(&update::current_app_bundle())?);
        return Ok(());
    }
    anyhow::ensure!(
        matches!(mode.as_str(), "editor" | "standalone"),
        "Expected a window fixture"
    );
    let standalone = mode == "standalone";
    let out = PathBuf::from(env::var_os("BB_THREAD_STORAGE").expect("child report directory"));
    assert_eq!(out.canonicalize()?, home.parent().unwrap().canonicalize()?);
    let server = Feed::bind()?;
    let destination = home.join("Applications/Milktown.app");
    fs::create_dir_all(&destination)?;
    fs::write(destination.join("original"), "prior version")?;
    let staging = home.join("staging");
    fs::create_dir(&staging)?;
    // This child has not started GPUI, AppKit or any worker threads yet.
    unsafe {
        env::set_var("MILKTOWN_UPDATE_URL", format!("{}/latest", server.base));
        if standalone {
            env::remove_var("MILKTOWN_UPDATE_TARGET");
        } else {
            env::set_var("MILKTOWN_UPDATE_TARGET", &destination);
        }
        env::set_var("TMPDIR", &staging);
    }
    let mut h = Harness::new();
    h.act("set:locale:English");
    if standalone {
        automatic_check(&mut h, &server)?;
    } else {
        metadata(&mut h, &server)?;
        release_versions(&mut h, &server)?;
        transport::exercise(&mut h, &server, home)?;
        bundle::discovery(&mut h, home)?;
        bundle::streamed_digest(&mut h)?;
        let archive = bundle::archives(&mut h, home, &destination)?;
        ready::exercise(&mut h, &server, &archive, &staging, &destination)?;
        h.act("set:locale:English");
        download::exercise(&mut h, &server, &staging, &destination)?;
    }
    assert_eq!(
        fs::read_to_string(destination.join("original"))?,
        "prior version"
    );
    fs::write(out.join("updates.json"), serde_json::to_vec(&h.checks)?)?;
    if mode == "editor" {
        bundle::handoff(&out, &home.join("build").join(update::ASSET_NAME))?;
    }
    Ok(())
}

struct Feed {
    listener: TcpListener,
    base: String,
}

impl Feed {
    fn bind() -> anyhow::Result<Self> {
        let listener = TcpListener::bind(("127.0.0.1", 0))?;
        listener.set_nonblocking(true)?;
        let base = format!("http://{}", listener.local_addr()?);
        Ok(Self { listener, base })
    }

    fn release(&self) -> Value {
        json!({
            "tag_name":"v9.9.9", "html_url":format!("{}/release", self.base),
            "assets":[{"name":"Milktown-arm64.zip","browser_download_url":format!("{}/archive", self.base)}]
        })
    }

    fn offer(&self, h: &mut Harness, release: &Value) -> anyhow::Result<()> {
        h.act("check-update");
        self.serve("/latest", release.to_string().as_bytes())?;
        await_dialog(h, "update-available", "Update Available (v9.9.9)");
        Ok(())
    }

    fn request(&self, path: &str) -> anyhow::Result<TcpStream> {
        self.request_while(path, || {})
    }

    fn request_while(&self, path: &str, mut advance: impl FnMut()) -> anyhow::Result<TcpStream> {
        let until = Instant::now() + TIMEOUT;
        let stream = loop {
            match self.listener.accept() {
                Ok((stream, _)) => break stream,
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    anyhow::ensure!(Instant::now() < until, "Waiting for {path}");
                    mac::call("pump", json!({"seconds":0.005}));
                    advance();
                }
                Err(e) => return Err(e.into()),
            }
        };
        stream.set_nonblocking(false)?;
        stream.set_read_timeout(Some(TIMEOUT))?;
        stream.set_write_timeout(Some(TIMEOUT))?;
        let mut reader = BufReader::new(&stream);
        let mut line = String::new();
        reader.read_line(&mut line)?;
        assert_eq!(line.split_whitespace().nth(1), Some(path), "{line}");
        loop {
            line.clear();
            if reader.read_line(&mut line)? == 0 || line == "\r\n" {
                break;
            }
        }
        Ok(stream)
    }

    fn serve(&self, path: &str, body: &[u8]) -> anyhow::Result<()> {
        Self::respond(self.request(path)?, body)
    }

    fn respond(mut stream: TcpStream, body: &[u8]) -> anyhow::Result<()> {
        write!(
            stream,
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        )?;
        Ok(stream.write_all(body)?)
    }
}

fn wait_for(h: &mut Harness, what: &str, mut ready: impl FnMut(&mut Harness) -> bool) {
    let until = Instant::now() + TIMEOUT;
    while !ready(h) {
        assert!(Instant::now() < until, "Expected {what}");
        mac::call("pump", json!({"seconds":0.005}));
        h.apply(|ed, w, cx| ed.tick(w, cx));
        h.draw();
    }
}

fn await_dialog(h: &mut Harness, id: &str, title: &str) {
    wait_for(h, title, |h| {
        h.apply(|ed, _, _| ed.active_dialog().is_some())
    });
    h.apply(|ed, _, _| assert_eq!(ed.active_dialog(), Some((id, title))));
}

fn metadata(h: &mut Harness, feed: &Feed) -> anyhow::Result<()> {
    h.text("未存稿");
    h.key("cmd-a");
    h.act("check-update");
    h.act("check-update");
    h.apply(|ed, _, _| assert_eq!(ed.visible_notice(), Some("Checking for updates…")));
    feed.serve("/latest", b"{")?;
    await_dialog(h, "info", "Update Check Failed");
    h.key("escape");
    assert_eq!(h.selected(), "未存稿");
    h.pass("update_invalid_release_preserves_the_draft_and_its_selection");
    Ok(())
}

fn release_versions(h: &mut Harness, feed: &Feed) -> anyhow::Result<()> {
    let mut release = feed.release();
    release["tag_name"] = json!("V9.10.1+build7");
    release["body"] = json!("# 变化\n```\n![截图](a)\n- **修正** `链接`\n更多");
    let info = update::parse_release(&release.to_string(), false).unwrap();
    assert_eq!(info.version.to_string(), "9.10.1");
    assert_eq!(info.title, "V9.10.1+build7");
    assert_eq!(info.summary, "变化\n修正 链接");
    assert!(update::is_newer(&info.tag, "v9.9.9"));
    assert!(!update::is_newer(&info.tag, "9.10.1+build2"));
    h.pass("update_stable_version_uses_numeric_order_and_ignores_build_metadata");

    for (field, value) in [
        ("draft", json!(true)),
        ("prerelease", json!(true)),
        ("tag_name", json!(" ")),
        ("tag_name", json!("v9.0.0.1")),
        ("assets", Value::Null),
        (
            "assets",
            json!([
                {}, {"name":"Milktown-arm64.zip"},
                {"name":"Milktown-source.zip","browser_download_url":"http://127.0.0.1/source"},
                {"name":"Milktown-arm64.zip","browser_download_url":"ftp://127.0.0.1/a"}
            ]),
        ),
    ] {
        let mut rejected = feed.release();
        rejected[field] = value;
        h.act("check-update");
        feed.serve("/latest", rejected.to_string().as_bytes())?;
        await_dialog(h, "info", "Update Check Failed");
        h.key("enter");
    }
    h.pass("update_rejects_drafts_prereleases_incomplete_assets_and_unsupported_versions");

    h.act("set:locale:简体中文");
    release["tag_name"] = json!(format!("v{}+build3", update::CURRENT_VERSION));
    h.act("check-update");
    feed.serve("/latest", release.to_string().as_bytes())?;
    await_dialog(h, "info", "已是最新版本");
    h.key("enter");
    for size in [0, 2_500_000] {
        let mut release = feed.release();
        release["assets"][0]["size"] = json!(size);
        h.act("check-update");
        feed.serve("/latest", release.to_string().as_bytes())?;
        await_dialog(h, "update-available", "发现新版本 v9.9.9");
        h.key("escape");
    }
    assert_eq!(h.source(), "未存稿");
    h.pass("update_chinese_dialog_distinguishes_the_installed_build_from_a_new_release");

    h.act("set:locale:English");
    h.act("check-update");
    feed.serve("/latest", feed.release().to_string().as_bytes())?;
    await_dialog(h, "update-available", "Update Available (v9.9.9)");
    h.act("secondary");
    h.apply(|ed, _, _| assert!(ed.active_dialog().is_none()));
    assert_eq!(h.source(), "未存稿");
    h.key("cmd-z");
    assert_eq!(h.source(), "");
    h.pass("update_release_page_choice_dismisses_the_prompt_without_editing_the_document");
    Ok(())
}

fn automatic_check(h: &mut Harness, feed: &Feed) -> anyhow::Result<()> {
    use crate::{Editor, Start};
    use gpui::{AppContext, px, size};
    use milktown::{editor::Runtime, settings::Prefs};

    assert!(update::current_app_bundle().is_none());
    h.win = h.cx.open_window(size(px(720.), px(700.)), |w, cx| {
        cx.new(|ctx| Editor::new(Start::SettingsAt(6), w, ctx))
    })?;
    h.draw();
    h.act("set:locale:English");
    h.click(290., 619., false);
    h.apply(|ed, _, _| assert_eq!(ed.visible_notice(), Some("Checking for updates…")));
    feed.serve("/latest", feed.release().to_string().as_bytes())?;
    await_dialog(h, "update-available", "Update Available (v9.9.9)");
    h.key("enter");
    await_dialog(h, "update-manual", "Manual Update Required");
    h.key("escape");
    h.pass("update_preferences_button_offers_manual_installation_outside_an_app_bundle");

    // Exercise the scheduled check with a normal runtime, with all unrelated
    // services disabled and no application bundle or installer in this child.
    let mut prefs = Prefs::default();
    for key in [
        "recent", "autoSave", "online", "follow", "spell", "top", "quitLast", "recovery",
    ] {
        prefs.set(key, false);
    }
    prefs.set("autoUpdate", true);
    prefs.set("locale", "English");
    let mut malformed = Harness::new();
    let mut installed = Harness::new();
    let mut disabled = Harness::new();
    for window in [&mut malformed, &mut installed, &mut disabled, &mut *h] {
        window
            .cx
            .update(|cx| cx.set_global(Runtime::new(prefs.clone(), false)));
        window.win = window.cx.open_window(size(px(960.), px(700.)), |w, cx| {
            cx.new(|ctx| Editor::new(Start::Blank, w, ctx))
        })?;
        window.draw();
    }
    disabled.act("set:autoUpdate:false");
    h.text("进行中的编辑");
    // Advance only the selected application's GPUI clock so each independent
    // startup receives its own response without waiting three times in series.
    let scheduled = |window: &mut Harness| {
        feed.request_while("/latest", || {
            window.cx.advance_clock(Duration::from_millis(250));
            window.cx.run_until_parked();
        })
    };
    let mut current = feed.release();
    current["tag_name"] = json!(update::CURRENT_VERSION);
    Feed::respond(scheduled(&mut malformed)?, b"{")?;
    Feed::respond(scheduled(&mut installed)?, current.to_string().as_bytes())?;
    let stream = scheduled(h)?;
    h.apply(|ed, _, _| assert!(ed.visible_notice().is_none()));
    Feed::respond(stream, feed.release().to_string().as_bytes())?;
    await_dialog(h, "update-available", "Update Available (v9.9.9)");
    h.key("escape");
    h.text("继续");
    assert_eq!(h.source(), "进行中的编辑继续");
    h.pass("update_automatic_check_is_silent_until_a_new_release_is_available");

    disabled.apply(|ed, w, cx| ed.tick(w, cx));
    disabled.act("check-update");
    feed.serve("/latest", b"{")?;
    await_dialog(&mut disabled, "info", "Update Check Failed");
    disabled.key("enter");
    h.pass("update_disabling_automatic_checks_after_launch_still_allows_manual_checks");

    for window in [&mut malformed, &mut installed] {
        window.apply(|ed, w, cx| ed.tick(w, cx));
        window.draw();
        window.apply(|ed, _, _| {
            assert!(ed.active_dialog().is_none() && ed.visible_notice().is_none())
        });
        feed.offer(window, &feed.release())?;
        window.key("escape");
    }
    h.pass(
        "update_automatic_checks_for_installed_or_malformed_versions_stay_silent_and_allow_retry",
    );

    Ok(())
}
