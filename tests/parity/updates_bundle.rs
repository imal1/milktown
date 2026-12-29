use super::{Command, Harness, Path, PathBuf, fs, json, update};
use std::os::unix::fs::{PermissionsExt, symlink};

fn pack(source: &Path) -> anyhow::Result<PathBuf> {
    let zip = source.with_file_name(update::ASSET_NAME);
    if zip.exists() {
        fs::remove_file(&zip)?;
    }
    let mut command = Command::new("/usr/bin/ditto");
    command.args(["-c", "-k"]);
    if source.is_dir() {
        command.arg("--keepParent");
    }
    anyhow::ensure!(command.arg(source).arg(&zip).status()?.success());
    Ok(zip)
}

fn reject(source: &Path, target: &Path, expected: &str) -> anyhow::Result<()> {
    let archive = pack(source)?;
    let stage = update::create_stage_dir()?;
    let result = update::prepare_install(
        stage.clone(),
        &archive,
        &update::sha256_file(&archive)?,
        "v9.9.9",
        target.to_owned(),
    );
    let error = result.unwrap_err();
    assert!(error.contains(expected), "{error}");
    fs::remove_dir_all(stage)?;
    Ok(())
}

pub(super) fn archives(h: &mut Harness, home: &Path, target: &Path) -> anyhow::Result<Vec<u8>> {
    assert!(!update::target_writable(Path::new("")));
    let package = home.join("build/Milktown.app");
    let contents = package.join("Contents");
    let plist = contents.join("Info.plist");
    let exe = contents.join("MacOS/milktown");
    fs::create_dir_all(exe.parent().unwrap())?;
    fs::write(&plist, "invalid")?;
    reject(&package, target, "Invalid Info.plist")?;
    fs::write(
        &plist,
        serde_json::to_vec(&json!({
            "CFBundleIdentifier":"io.milktown.editor", "CFBundleExecutable":"milktown",
            "CFBundlePackageType":"APPL", "CFBundleShortVersionString":"9.9.9"
        }))?,
    )?;
    anyhow::ensure!(
        Command::new("/usr/bin/plutil")
            .args(["-convert", "xml1"])
            .arg(&plist)
            .status()?
            .success()
    );
    reject(&package, target, "missing executable")?;
    fs::copy("/usr/bin/true", &exe)?;
    fs::set_permissions(&exe, fs::Permissions::from_mode(0o644))?;
    reject(&package, target, "not runnable")?;
    fs::set_permissions(&exe, fs::Permissions::from_mode(0o755))?;
    reject(&package, target, "signature verification")?;
    h.pass("update_refuses_invalid_property_lists_missing_or_nonrunnable_executables_and_unsigned_apps");

    let alias = contents.join("Alias");
    symlink("Info.plist", &alias)?;
    reject(&package, target, "symbolic link")?;
    fs::remove_file(alias)?;
    let file = home.join("Milktown.app");
    fs::write(&file, "not an application")?;
    reject(&file, target, "Invalid Milktown.app entry")?;
    let notes = home.join("Notes.txt");
    fs::write(&notes, "release notes")?;
    reject(&notes, target, "does not contain Milktown.app")?;
    h.pass("update_requires_a_bundle_directory_with_no_symbolic_links");

    let stage = update::create_stage_dir()?;
    for (hash, message) in [
        ("invalid".to_owned(), "Missing SHA-256 checksum"),
        (update::sha256_file(&notes)?, "extraction failed"),
    ] {
        let error =
            update::prepare_install(stage.clone(), &notes, &hash, "v9.9.9", target.to_owned())
                .unwrap_err();
        assert!(error.contains(message), "{error}");
    }
    fs::remove_dir_all(stage)?;
    h.pass("update_rejects_missing_checksums_and_corrupt_archives_with_valid_digests");

    anyhow::ensure!(
        Command::new("/usr/bin/codesign")
            .args(["--sign", "-", "--timestamp=none", "--force"])
            .arg(&package)
            .status()?
            .success()
    );
    reject(
        &package,
        &home.join("gone/Milktown.app"),
        "No write permission",
    )?;
    assert_eq!(
        fs::read_to_string(target.join("original"))?,
        "prior version"
    );
    h.pass("update_rechecks_the_destination_after_verifying_a_signed_package");
    Ok(fs::read(pack(&package)?)?)
}

// The public file checker also accepts streams. A producing pipe allows short
// reads, unlike an ordinary local archive. Use the NIST million-'a' fixture.
pub(super) fn streamed_digest(h: &mut Harness) -> anyhow::Result<()> {
    use std::{
        io::{Write, pipe},
        os::fd::AsRawFd,
        thread,
    };
    let (reader, mut writer) = pipe()?;
    let input = PathBuf::from(format!("/dev/fd/{}", reader.as_raw_fd()));
    let feeder = thread::spawn(move || -> std::io::Result<()> {
        // Start with a few small fragments before transferring the remainder.
        for _ in 0..100 {
            writer.write_all(&[b'a'; 10])?;
            thread::yield_now();
        }
        for _ in 0..999 {
            writer.write_all(&[b'a'; 1000])?;
        }
        Ok(())
    });
    let digest = update::sha256_file(&input);
    drop(reader);
    feeder.join().unwrap()?;
    assert_eq!(
        digest?,
        "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0"
    );
    h.pass("update_file_verification_accepts_short_reads_of_a_standard_digest_fixture");
    Ok(())
}

// Only the interaction test executable is copied. The probe exits before
// initializing AppKit and never launches a bundle through the system.
pub(super) fn discovery(h: &mut Harness, home: &Path) -> anyhow::Result<()> {
    let root = home.canonicalize()?.join("Fixture.app");
    let mut probe = home.join("probe");
    fs::copy(std::env::current_exe()?, &probe)?;
    for (folder, expected) in [("Resources", None), ("Contents", Some(root.clone()))] {
        let dir = root.join(folder).join("MacOS");
        fs::create_dir_all(&dir)?;
        let next = dir.join("probe");
        fs::rename(&probe, &next)?;
        probe = next;
        let output = Command::new(&probe)
            .args(["--update-fixtures", "location"])
            .env_remove("MILKTOWN_UPDATE_URL")
            .env_remove("MILKTOWN_UPDATE_TARGET")
            .output()?;
        anyhow::ensure!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(
            serde_json::from_slice::<Option<PathBuf>>(&output.stdout)?,
            expected
        );
    }
    h.pass("update_discovers_the_running_bundle_only_under_contents_macos");
    Ok(())
}

// The helper must wait for the editor process to exit. Its only target is
// this new, private directory containing a text file, and relaunch is off.
pub(super) fn handoff(root: &Path, zip: &Path) -> anyhow::Result<()> {
    let work = root.join("handoff");
    fs::create_dir(&work)?;
    let target = work.join("test-copy");
    fs::create_dir(&target)?;
    fs::write(target.join("old"), "original")?;
    let prepared = update::prepare_install(
        work.join("stage"),
        zip,
        &update::sha256_file(zip)?,
        "v9.9.9",
        target.clone(),
    )
    .unwrap();
    update::spawn_apply_and_relaunch(&prepared, false)?;
    assert_eq!(fs::read_to_string(target.join("old"))?, "original");
    Ok(())
}

pub(super) fn after_exit(h: &mut Harness, root: &Path) -> anyhow::Result<()> {
    let work = root.join("handoff");
    let until = std::time::Instant::now() + super::TIMEOUT;
    while work.join("stage").exists() {
        anyhow::ensure!(
            std::time::Instant::now() < until,
            "Waiting for the test copy"
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let target = work.join("test-copy");
    assert!(!target.join("old").exists());
    assert!(target.join("Contents/MacOS/milktown").is_file());
    assert!(fs::read_to_string(target.join("Contents/Info.plist"))?.contains("9.9.9"));
    assert_eq!(fs::read_dir(work)?.count(), 1);
    h.pass("update_applies_only_to_the_test_copy_after_editor_exit_and_cleans_up");
    Ok(())
}
