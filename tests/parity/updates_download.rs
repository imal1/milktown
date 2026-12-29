use super::{Feed, Harness, Path, Write, await_dialog, fs, json, update, wait_for};

const ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

pub(super) fn exercise(
    h: &mut Harness,
    feed: &Feed,
    staging: &Path,
    target: &Path,
) -> anyhow::Result<()> {
    let mut release = feed.release();
    release["assets"][0]["digest"] = json!("sha256:short");
    feed.offer(h, &release)?;
    h.key("enter");
    await_dialog(h, "update-failed", "Update Failed");
    h.key("enter");
    h.apply(|ed, _, _| assert!(ed.active_dialog().is_none()));
    assert!(fs::read_dir(staging)?.next().is_none());
    h.pass("update_rejects_a_missing_digest_without_downloading_an_archive");

    let sums = format!("invalid\n{ABC}\n{ABC}  Milktown-source.zip\n");
    assert_eq!(update::parse_sha256sums(&sums, update::ASSET_NAME), None);
    release["assets"].as_array_mut().unwrap().push(json!({
        "name":"SHA256SUMS.txt","browser_download_url":format!("{}/sums",feed.base)
    }));
    feed.offer(h, &release)?;
    h.key("enter");
    h.apply(|ed, _, _| assert_eq!(ed.visible_notice(), Some("Fetching checksums…")));
    h.act("check-update");
    h.apply(|ed, _, _| assert_eq!(ed.visible_notice(), Some("Downloading update…")));
    feed.serve("/sums", sums.as_bytes())?;
    await_dialog(h, "update-failed", "Update Failed");
    h.key("escape");
    assert!(fs::read_dir(staging)?.next().is_none());
    h.pass("update_requires_the_arm64_checksum_and_does_not_start_a_second_check");

    let binary = format!("{sums}{} *build/Milktown-arm64.zip\n", ABC.to_uppercase());
    assert_eq!(
        update::parse_sha256sums(&binary, update::ASSET_NAME).as_deref(),
        Some(ABC)
    );
    feed.offer(h, &release)?;
    h.key("enter");
    feed.serve("/sums", binary.as_bytes())?;
    wait_for(h, "archive download", |h| {
        h.apply(|ed, _, _| ed.visible_notice() == Some("Downloading update…"))
    });
    h.act("check-update");
    write!(
        feed.request("/archive")?,
        "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
    )?;
    await_dialog(h, "update-failed", "Update Failed");
    h.key("escape");
    assert!(fs::read_dir(staging)?.next().is_none());
    h.pass("update_accepts_nested_binary_checksum_entries_and_cleans_up_failed_downloads");

    let mut release = feed.release();
    release["assets"][0]["digest"] = json!(format!("sha256:{ABC}"));
    let install = target.parent().unwrap();
    let backup = install.with_file_name("moved");
    fs::rename(install, &backup)?;
    feed.offer(h, &release)?;
    h.key("enter");
    await_dialog(h, "update-manual", "Manual Update Required");
    h.key("enter");
    fs::rename(backup, install)?;
    assert!(fs::read_dir(staging)?.next().is_none());
    h.pass("update_offers_a_manual_download_if_the_install_folder_is_unavailable");

    feed.offer(h, &release)?;
    fs::remove_dir(staging)?;
    fs::write(staging, "unavailable")?;
    h.key("enter");
    await_dialog(h, "update-failed", "Update Failed");
    h.key("escape");
    assert_eq!(fs::read_to_string(staging)?, "unavailable");
    fs::remove_file(staging)?;
    fs::create_dir(staging)?;
    h.pass("update_stops_when_the_temporary_volume_is_unavailable");

    feed.offer(h, &release)?;
    h.key("enter");
    feed.serve("/archive", b"corrupt")?;
    await_dialog(h, "update-failed", "Update Failed");
    h.key("escape");
    assert!(fs::read_dir(staging)?.next().is_none());
    assert_eq!(
        fs::read_to_string(target.join("original"))?,
        "prior version"
    );
    h.pass("update_verification_failure_removes_the_download_and_leaves_the_original_intact");

    feed.offer(h, &release)?;
    h.key("enter");
    let pending = feed.request("/archive")?;
    assert!(fs::read_dir(staging)?.next().is_some());
    h.apply(|ed, w, cx| ed.command("close", w, cx));
    assert!(!h.cx.update(|cx| cx.windows().contains(&h.win.into())));
    drop(pending);
    assert!(fs::read_dir(staging)?.next().is_none());
    h.pass("update_closing_the_window_during_download_cancels_the_transfer_and_removes_staging");
    Ok(())
}
