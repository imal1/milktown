use super::{Feed, Harness, Path, TIMEOUT, Value, Write, await_dialog, json, mac, update};
use std::time::Instant;

fn receive(id: u64) -> Value {
    let until = Instant::now() + TIMEOUT;
    loop {
        mac::call("pump", json!({"seconds":0.005}));
        if let Some(value) = mac::take(id) {
            return value;
        }
        assert!(
            Instant::now() < until,
            "Waiting for the system download result"
        );
    }
}

pub(super) fn exercise(h: &mut Harness, feed: &Feed, home: &Path) -> anyhow::Result<()> {
    let archive = format!("{}/archive", feed.base);
    for allowed in [
        "http://localhost/a",
        "http://localhost:8080/a",
        "http://[::1]/a",
        "http://[::1]:8080/a",
    ] {
        assert!(update::url_allowed(allowed, false));
        assert!(!update::url_allowed(allowed, true));
    }
    assert!(!update::url_allowed("http://user@127.0.0.1/a", false));
    let job = h.apply(|_, w, _| mac::start(Some(w), "http-get", json!({"url":archive})));
    assert_eq!(receive(job)["error"], "Invalid update URL");
    let job = h.apply(|_, w, _| {
        mac::start(
            Some(w),
            "download-file",
            json!({"url":archive,"httpsOnly":false}),
        )
    });
    assert_eq!(receive(job)["error"], "Missing download path");
    h.pass("update_requires_https_by_default_and_a_destination_for_archive_downloads");

    let redirected = format!("{}/published", feed.base);
    h.act("check-update");
    write!(
        feed.request("/latest")?,
        "HTTP/1.1 302 Found\r\nLocation: {redirected}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
    )?;
    feed.serve("/published", feed.release().to_string().as_bytes())?;
    await_dialog(h, "update-available", "Update Available (v9.9.9)");
    h.key("escape");
    h.pass("update_follows_a_valid_local_release_redirect");

    for response in [
        "HTTP/1.1 302 Found\r\nLocation: ftp://127.0.0.1/no\r\nContent-Length: 0",
        "HTTP/1.1 503 Unavailable\r\nContent-Length: 0",
        "HTTP/1.1 200 OK\r\nContent-Length: 2097153",
    ] {
        h.act("check-update");
        write!(
            feed.request("/latest")?,
            "{response}\r\nConnection: close\r\n\r\n"
        )?;
        await_dialog(h, "info", "Update Check Failed");
        h.key("escape");
    }
    h.act("check-update");
    feed.serve("/latest", b"\xff\xfe")?;
    await_dialog(h, "info", "Update Check Failed");
    h.key("enter");
    h.pass("update_blocks_disallowed_redirects_http_errors_truncated_metadata_and_invalid_utf8");

    let dest = home.join("download.zip");
    let download = |h: &mut Harness, path: &Path| {
        h.apply(|_, w, _| {
            mac::start(
                Some(w),
                "download-file",
                json!({"url":archive, "httpsOnly":false, "path":path, "maxBytes":8}),
            )
        })
    };
    let job = download(h, &dest);
    write!(
        feed.request("/archive")?,
        "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n4\r\n1234\r\n4\r\n5678\r\n0\r\n\r\n"
    )?;
    assert_eq!(receive(job)["bytes"], 8);
    assert_eq!(std::fs::read(&dest)?, b"12345678");
    std::fs::remove_file(&dest)?;
    let job = download(h, &dest);
    write!(
        feed.request("/archive")?,
        "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n4\r\n1234\r\n5\r\n56789\r\n0\r\n\r\n"
    )?;
    assert_eq!(receive(job)["error"], "Update file too large");
    assert!(!dest.exists());
    h.pass("update_removes_partial_files_when_a_chunked_response_exceeds_the_byte_limit");

    let job = download(h, &dest);
    feed.serve("/archive", b"123456789")?;
    assert_eq!(receive(job)["error"], "Update file too large");
    assert!(!dest.exists());
    h.pass("update_rejects_an_oversized_content_length_before_saving_the_archive");

    let missing = home.join("missing/download.zip");
    let job = download(h, &missing);
    feed.serve("/archive", b"data")?;
    assert_eq!(receive(job)["error"], "Could not create download file");
    assert!(!missing.exists());
    h.pass("update_download_reports_a_missing_destination_directory");
    Ok(())
}
