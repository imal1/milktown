use super::{Harness, mac, notice, replace, wait_for};
use gpui::EntityInputHandler;
use std::{fs, os::unix::fs::PermissionsExt, path::Path};

pub(super) fn exercise(h: &mut Harness, root: &Path) -> anyhow::Result<()> {
    let source = "![插图](回声.png)";
    replace(h, source);
    let tool = root.join("local uploader.sh");
    fs::write(
        &tool,
        "#!/bin/sh\necho 'http://127.0.0.1/uploaded.png'\nprintf 'quota exceeded' >&2\nexit 2\n",
    )?;
    fs::set_permissions(&tool, fs::Permissions::from_mode(0o700))?;
    h.act(&format!("set:uploader:{}", tool.display()));
    h.act("upload-one");
    assert_eq!(notice(h), "quota exceeded");
    assert_eq!(h.source(), source);
    h.pass("uploader_nonzero_exit_rejects_stdout_and_reports_stderr");

    fs::write(&tool, "#!/bin/sh\nexit 13\n")?;
    h.act("upload-one");
    assert!(notice(h).contains("13"), "{}", notice(h));
    assert_eq!(h.source(), source);
    h.act("test_uploader");
    h.key("enter");
    h.apply(|ed, _, _| assert_eq!(ed.active_dialog(), Some(("info", "Upload failed"))));
    h.key("enter");
    assert_eq!(h.source(), source);
    h.pass("silent_upload_failure_shows_exit_status_and_test_upload_has_a_failure_dialog");

    fs::write(
        root.join("local uploader.sh.out"),
        vec![b'x'; 4 * 1024 * 1024 + 1],
    )?;
    fs::write(&tool, "#!/bin/sh\nexec /bin/cat \"$0.out\"\n")?;
    h.act("upload-all");
    assert_eq!(notice(h), "Upload tool returned too much data");
    assert_eq!(h.source(), source);
    h.pass("oversized_upload_response_is_rejected_without_changing_the_document");

    fs::write(&tool, "#!/bin/sh\necho 'http://127.0.0.1/uploaded.png'\n")?;
    // Edit before yielding the event loop to the uploader's completion.
    h.apply(|ed, w, cx| {
        ed.command("upload-one", w, cx);
        ed.replace_text_in_range(None, " 新内容", w, cx);
    });
    h.draw();
    assert_eq!(notice(h), "Document changed during upload");
    assert_eq!(h.source(), format!("{source} 新内容"));
    h.key("cmd-z");
    assert_eq!(h.source(), source);
    h.pass("a_late_upload_cannot_overwrite_a_newer_edit_or_add_an_undo_step");

    let missing = root.join("missing-uploader");
    h.act(&format!("set:uploader:{}", missing.display()));
    h.act("upload-one");
    assert!(notice(h).starts_with(missing.to_str().unwrap()));
    for setting in ["set:uploader:", "set:uploader:relative-path"] {
        h.act(setting);
        h.act("upload-one");
        assert_eq!(notice(h), "Set an upload program in Preferences → Image");
    }
    h.act("set:imageService:PicGo");
    for port in ["0", "65536"] {
        h.act(&format!("set:imagePort:{port}"));
        h.act("upload-one");
        assert_eq!(notice(h), "Invalid port");
    }
    assert_eq!(h.source(), source);
    h.pass("invalid_program_or_port_reports_configuration_errors_before_upload");

    h.act("set:imageService:Custom");
    h.act(&format!("set:uploader:{}", tool.display()));
    replace(h, "![遗失](missing.png)\n\n![不支持](手稿.md)");
    h.act("upload-all");
    assert_eq!(notice(h), "No local images found");
    assert_eq!(h.source(), "![遗失](missing.png)\n\n![不支持](手稿.md)");
    h.pass("upload_all_skips_missing_images_and_non_image_files");
    loopback(h, root)?;
    Ok(())
}

// Provide the PicGo endpoint and images on one ephemeral loopback port.
fn loopback(h: &mut Harness, root: &Path) -> anyhow::Result<()> {
    use std::{
        io::{BufRead, BufReader, Read, Write},
        net::TcpListener,
        sync::mpsc,
        thread,
        time::Duration,
    };
    let listener = TcpListener::bind(("127.0.0.1", 0))?;
    let port = listener.local_addr()?.port();
    listener.set_nonblocking(true)?;
    let expected = root.join("回声.png");
    let png = fs::read(&expected)?;
    let (stop, done) = mpsc::channel::<()>();
    let server = thread::spawn(move || -> std::io::Result<()> {
        while done.recv_timeout(Duration::from_millis(2)) == Err(mpsc::RecvTimeoutError::Timeout) {
            let (mut stream, _) = match listener.accept() {
                Ok(socket) => socket,
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => continue,
                Err(e) => return Err(e),
            };
            stream.set_nonblocking(false)?;
            stream.set_read_timeout(Some(Duration::from_secs(2)))?;
            let mut reader = BufReader::new(&stream);
            let mut request = String::new();
            reader.read_line(&mut request)?;
            let mut length = 0;
            for line in reader.by_ref().lines() {
                let line = line?;
                if line.is_empty() {
                    break;
                }
                if let Some(size) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    length = size.trim().parse::<usize>().unwrap();
                }
            }
            assert!(length < 8192);
            let mut body = vec![0; length];
            reader.read_exact(&mut body)?;
            let (status, mime, data): (_, _, &[u8]) = if request.starts_with("POST /upload ") {
                assert_eq!(
                    serde_json::from_slice::<serde_json::Value>(&body).unwrap(),
                    serde_json::json!({"list": [expected]})
                );
                (
                    "200 OK",
                    "application/json",
                    br#"{"success":false,"message":"access denied"}"#,
                )
            } else if request.starts_with("GET /broken ") {
                ("404 Not Found", "text/plain", b"")
            } else {
                ("200 OK", "image/png", &png)
            };
            let _ = write!(
                stream,
                "HTTP/1.1 {status}\r\nContent-Type: {mime}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                data.len()
            );
            let _ = stream.write_all(data);
        }
        Ok(())
    });
    replace(h, "![插图](回声.png)");
    h.act("set:imageService:PicList");
    h.act(&format!("set:imagePort:{port}"));
    h.act("upload-all");
    assert_eq!(notice(h), "access denied");
    assert_eq!(h.source(), "![插图](回声.png)");
    h.pass("loopback_upload_rejection_reports_the_server_message_without_rewriting_links");
    h.act("set:imageService:Custom");
    let base = format!("http://127.0.0.1:{port}");
    fs::write(
        root.join("local uploader.sh"),
        format!("#!/bin/sh\nset -eu\n[ -f \"$1\" ]\necho '{base}/done.png'\n"),
    )?;
    h.act("set:online:true");
    rehost(h, &base);
    download(h, root, &base)?;
    h.act("set:online:false");
    drop(stop);
    server.join().unwrap()?;
    Ok(())
}

fn rehost(h: &mut Harness, base: &str) {
    let broken = format!("![缺图]({base}/broken)");
    replace(h, &broken);
    h.act("upload-one");
    wait_for(h, "missing remote image", |h| notice(h) == "HTTP 404");
    assert_eq!(h.source(), broken);
    h.pass("failed_remote_download_cannot_be_submitted_for_rehosting");

    let image = format!("![图]({base}/photo.png)");
    replace(h, &image);
    h.act("upload-one");
    h.act("upload-one");
    assert_eq!(notice(h), "A download is already in progress");
    wait_for(h, "rehosted URL", |h| notice(h) == "Upload successful");
    assert_eq!(h.source(), format!("![图]({base}/done.png)"));
    h.key("cmd-z");
    assert_eq!(h.source(), image);
    h.pass("rehost_ignores_overlapping_requests_and_rewrites_only_once");

    let same = format!("![图]({base}/done.png)");
    replace(h, &same);
    h.act("upload-one");
    wait_for(h, "unchanged URL", |h| notice(h) == "Upload successful");
    assert_eq!(h.source(), same);
    h.key("cmd-z");
    assert_eq!(h.source(), image);
    h.pass("rehosting_to_the_same_url_does_not_consume_an_extra_undo_step");

    h.act("set:applyRemote:true");
    let prefix = "---\ntypora-copy-images-to: upload\n---\n\n";
    replace(h, prefix);
    mac::clipboard(&image, None);
    h.key("cmd-v");
    assert_eq!(h.source(), format!("{prefix}{image}"));
    h.apply(|ed, _, _| assert_eq!(ed.active_dialog().unwrap().0, "image-request"));
    h.key("enter");
    wait_for(h, "confirmed rehost", |h| h.source().contains("/done.png"));
    assert_eq!(h.source(), format!("{prefix}![图]({base}/done.png)"));
    h.pass("document_requested_upload_of_a_pasted_remote_image_waits_for_consent");
}

fn download(h: &mut Harness, root: &Path, base: &str) -> anyhow::Result<()> {
    let remote = format!("![图]({base}/pasted.png)");
    let prefix = "---\ntypora-copy-images-to: collected\n---\n\n";
    replace(h, prefix);
    mac::clipboard(&remote, None);
    h.key("cmd-v");
    wait_for(h, "download to document directory", |h| {
        notice(h) == "Images saved"
    });
    assert_eq!(h.source(), format!("{prefix}![图](collected/pasted.png)"));
    assert_eq!(
        fs::read(root.join("collected/pasted.png"))?,
        fs::read(root.join("回声.png"))?
    );
    h.pass("paste_remote_image_obeys_yaml_copy_folder_and_keeps_original_bytes");

    let blocked = root.join("blocked");
    replace(h, &remote);
    h.apply(|ed, w, cx| ed.transfer_images("image-copy", &blocked, w, cx));
    assert_eq!(
        notice(h),
        fs::create_dir_all(&blocked).unwrap_err().to_string()
    );
    let gone = root.join("gone");
    h.apply(|ed, w, cx| ed.transfer_images("image-copy", &gone, w, cx));
    fs::remove_dir(&gone)?;
    wait_for(h, "download destination error", |h| {
        notice(h).starts_with("Image operation failed")
    });
    assert_eq!(h.source(), remote);
    assert!(!gone.exists());
    h.pass("download_into_blocked_or_disappearing_destination_keeps_the_source_url");

    h.key("cmd-a");
    mac::clipboard(&remote, None);
    h.key("cmd-v");
    assert_eq!(h.source(), remote);
    h.act("set:images:Assets");
    h.key("cmd-a");
    mac::clipboard("普通文字", None);
    h.key("cmd-v");
    assert_eq!(h.source(), "普通文字");
    assert!(!root.join("assets").exists());
    h.act("set:applyRemote:false");
    h.act("set:images:Keep");
    h.pass("keep_remote_urls_or_paste_regular_text_without_creating_an_assets_folder");
    Ok(())
}
