//! File-system tests run in a private support directory. The child process exits
//! with dirty buffers, exercising the same recovery scan as a fresh launch.
use milktown::{
    document::Document,
    mac,
    settings::Prefs,
    storage::{self, FileState},
};
use serde_json::json;
use std::{
    fs, io,
    os::unix::fs::{PermissionsExt, symlink},
    path::{Path, PathBuf},
    process::Command,
};
#[path = "parity/files_storage.rs"]
mod storage_cases;

struct Temporary(PathBuf);
impl Drop for Temporary {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn pass(name: &str) {
    println!("test files::{name} ... ok")
}
fn checkpoint(path: &Path) -> anyhow::Result<()> {
    let mut saved = FileState::new();
    let mut first = saved.load(path)?;
    first.to(first.len(), false);
    first.input(None, "崩溃之前");
    saved.checkpoint(&first)?;
    first.compose(None, "ni", Some(2..2));
    saved.checkpoint(&first)?;
    let mut draft = FileState::new();
    let mut second = Document::new("");
    second.insert("Untitled 👨‍👩‍👧");
    draft.checkpoint(&second)?;
    assert!(
        storage::recoveries().is_empty(),
        "An active process owns these drafts"
    );
    std::process::exit(0)
}
fn main() -> anyhow::Result<()> {
    if std::env::args_os()
        .nth(1)
        .is_some_and(|s| s == "--default-home")
    {
        let home = PathBuf::from(std::env::var_os("HOME").unwrap());
        assert_eq!(
            storage::root(),
            home.join("Library/Application Support/Milktown")
        );
        assert!(storage::recoveries().is_empty());
        return storage_cases::private_home(&home);
    }
    if let Some(arg) = std::env::args_os().nth(1).filter(|s| s == "--new-session") {
        let _ = arg;
        return checkpoint(&storage::root().join("活页.md"));
    }
    let root = std::env::temp_dir().join(format!(
        "milktown-files-{}-{}",
        std::process::id(),
        storage::now()
    ));
    fs::create_dir(&root)?;
    let _tmp = Temporary(root.clone());
    // All environment changes precede framework initialization.
    unsafe { std::env::set_var("MILKTOWN_HOME", &root) }
    assert_eq!(storage::root(), root);
    let status = Command::new(std::env::current_exe()?)
        .arg("--default-home")
        .env_remove("MILKTOWN_HOME")
        .env("HOME", &root)
        .status()?;
    assert!(status.success());
    pass("milktown_default_and_isolated_support_directories");
    let output = root.join("Exported.md");
    fs::write(&output, "保留文稿")?;
    let stage = storage::ExternalOutput::new(&output)?;
    let temporary = stage.staged();
    fs::write(&temporary, "不完整输出")?;
    drop(stage);
    assert_eq!(fs::read_to_string(&output)?, "保留文稿");
    assert!(!temporary.exists());
    let stage = storage::ExternalOutput::new(&output)?;
    fs::write(stage.staged(), "已完成")?;
    fs::write(&output, "他人稍后写入")?;
    assert_eq!(
        stage.publish().unwrap_err().kind(),
        io::ErrorKind::AlreadyExists
    );
    assert_eq!(fs::read_to_string(&output)?, "他人稍后写入");
    let stage = storage::ExternalOutput::new(&output)?;
    symlink(&output, stage.staged())?;
    assert!(stage.publish().is_err());
    let other = root.join("Other.md");
    fs::write(&other, "未动")?;
    assert!(storage::move_new(&other, &output).is_err());
    assert_eq!(fs::read_to_string(&other)?, "未动");
    assert_eq!(fs::read_to_string(&output)?, "他人稍后写入");
    pass("export_conflicts_and_move_preserve_existing_files");
    let mut buffer = Document::new("A\nB\r\n");
    buffer.eol = "\r\n";
    buffer.to(buffer.len(), false);
    buffer.insert("中文");
    buffer.to(0, true);
    let mut recovery = FileState::new();
    recovery.checkpoint(&buffer)?;
    let item = storage::read_json(&recovery.recovery).unwrap();
    let (mut restored, loaded) = FileState::restore(recovery.recovery, item);
    assert_eq!(buffer.sel, loaded.sel);
    assert_eq!(loaded.eol, "\r\n");
    assert_eq!(loaded.source(), buffer.source());
    restored.discard();
    pass("recovery_preserves_reversed_selection_and_mixed_eol");
    let path = root.join("活页.md");
    let original = "\u{feff}# 正文\r\n\r\n  Mixed  \n";
    fs::write(&path, original)?;
    fs::set_permissions(&path, fs::Permissions::from_mode(0o640))?;
    let status = Command::new(std::env::current_exe()?)
        .arg("--new-session")
        .status()?;
    assert!(status.success());
    assert_eq!(fs::read_to_string(&path)?, original);
    fs::write(&path, "Other version")?;
    let drafts = storage::recoveries();
    assert_eq!(drafts.len(), 2);
    for (recovery, record) in drafts {
        let (mut state, mut doc) = FileState::restore(recovery, record);
        assert!(doc.dirty());
        assert_eq!(doc.cursor(), doc.len());
        if state.path.is_none() {
            assert_eq!(doc.source(), "Untitled 👨‍👩‍👧");
            assert!(!state.conflict);
            state.save(&mut doc, &root.join("Draft.md"), false)?;
        } else {
            assert!(state.conflict);
            assert_eq!(doc.disk_text(), format!("{original}崩溃之前"));
            assert_eq!(
                state.save(&mut doc, &path, false).unwrap_err().kind(),
                io::ErrorKind::AlreadyExists
            );
            assert_eq!(fs::read_to_string(&path)?, "Other version");
            state.save(&mut doc, &root.join("Recovered.md"), false)?;
        }
        assert!(!state.recovery.exists());
        assert!(!doc.dirty());
    }
    pass("restore_child_session_preserves_both_documents");
    let mut state = FileState::new();
    let link = root.join("document link.md");
    symlink(&path, &link)?;
    let tag = "io.milktown.test";
    assert!(
        Command::new("/usr/bin/xattr")
            .args(["-w", tag, "保留标签"])
            .arg(&path)
            .status()?
            .success()
    );
    let mut doc = state.load(&link)?;
    doc.to(doc.len(), false);
    doc.insert(" · local");
    state.checkpoint(&doc)?;
    assert!(state.recovery.is_file());
    doc.undo(false);
    state.checkpoint(&doc)?;
    assert!(!state.recovery.exists());
    doc.undo(true);
    state.save(&mut doc, &link, false)?;
    assert!(link.is_symlink());
    assert_eq!(fs::read_to_string(&path)?, "Other version · local");
    assert_eq!(fs::metadata(&path)?.permissions().mode() & 0o777, 0o640);
    assert!(
        !fs::read_dir(&root)?
            .flatten()
            .any(|e| e.file_name().to_string_lossy().ends_with(".tmp"))
    );
    pass("atomic_save_permissions_symlink_checkpoint");
    let base = path.with_file_name("移动目录");
    fs::create_dir_all(&base)?;
    let a = base.join("文档 1.md");
    let b = base.join("日记.md");
    fs::write(&a, "午后")?;
    let mut moved = FileState::new();
    let mut original = moved.load(&a)?;
    fs::rename(&a, &b)?;
    assert_eq!(moved.moved_to(), Some(b.canonicalize()?));
    moved.relink(b.canonicalize()?);
    assert!(!moved.external());
    original.insert("☁️");
    moved.save(&mut original, &b, false)?;
    let next = base.with_file_name("新位置");
    fs::rename(&base, &next)?;
    let file = next.join("日记.md");
    assert_eq!(moved.moved_to(), Some(file.canonicalize()?));
    fs::create_dir(&base)?;
    fs::write(&b, "replaced")?;
    assert!(moved.moved_to().is_none() && moved.external());
    fs::remove_file(&b)?;
    fs::write(&file, "changed after rename")?;
    moved.relink(moved.moved_to().unwrap());
    assert!(moved.external());
    let fake_trash = base.join(".Trash");
    fs::create_dir(&fake_trash)?;
    fs::rename(&file, fake_trash.join("日记.md"))?;
    assert!(moved.moved_to().is_none());
    pass("finder_rename_after_atomic_save_folder_replacement_and_trash");
    let value = Command::new("/usr/bin/xattr")
        .args(["-p", tag])
        .arg(&path)
        .output()?;
    assert!(value.status.success());
    assert_eq!(String::from_utf8(value.stdout)?.trim(), "保留标签");
    pass("extended_attributes_survive_atomic_replacement");
    doc.insert(" newest");
    fs::remove_file(&path)?;
    assert!(state.external());
    assert!(state.save(&mut doc, &path, false).is_err());
    assert!(!path.exists());
    state.save(&mut doc, &path, true)?;
    assert_eq!(doc.source(), fs::read_to_string(&path)?);
    pass("external_deletion_requires_explicit_overwrite");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o444))?;
    doc = state.load(&path)?;
    assert!(doc.readonly);
    assert!(state.save(&mut doc, &path, true).is_err());
    let binary = root.join("binary.md");
    fs::write(&binary, b"AA\0BB")?;
    assert!(state.load(&binary).is_err());
    assert_eq!(state.path, Some(path.canonicalize()?));
    let copy = root.join("editable.md");
    let old_data = fs::read(&path)?;
    state.save(&mut doc, &copy, false)?;
    assert!(!doc.readonly);
    doc.insert("Changed.");
    state.save(&mut doc, &copy, false)?;
    assert_ne!(fs::read(&copy)?, old_data);
    assert_eq!(fs::read(&path)?, old_data);
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600))?;
    pass("protect_read_only_and_nontext");
    pass("save_as_writable_copy_keeps_readonly_original");
    let picture = root.join("图 1#%.png");
    fs::write(&picture, b"fixture")?;
    assert_eq!(
        storage::local_path("图%201%23%25.png", Some(&path), None),
        Some(picture.clone())
    );
    assert_eq!(storage::relative(&picture, &root), "图 1#%.png");
    assert_eq!(
        storage::local_path("/img/a.png", Some(&path), Some(&root)),
        Some(root.join("img/a.png"))
    );
    assert!(storage::local_path("https://example.org/image.png", Some(&path), None).is_none());
    pass("resolve_local_paths_and_root_urls");
    for (url, name) in [
        ("Name%20%u540D%u5B57.png", "Name 名字.png"),
        ("%uD83D%uDE03.png", "😃.png"),
        ("%uD83D.png", "%uD83D.png"),
        ("%u002F.png", "%u002F.png"),
        ("%25u540D.png", "%u540D.png"),
    ] {
        assert_eq!(
            storage::local_path(url, Some(&path), None),
            Some(root.join(name))
        );
    }
    fs::write(root.join("%u4E00.png"), b"literal")?;
    assert_eq!(
        storage::local_path("%u4E00.png", Some(&path), None),
        Some(root.join("%u4E00.png"))
    );
    pass("legacy_utf16_image_urls_literal_filename_and_separator");
    let option = |s: &str| storage::image_option(s.lines(), "typora-copy-images-to");
    for (raw, expected) in [
        ("'book''s #1'  # assets", "book's #1"),
        ("\"含有\\\"的 # 路径\" # 资源", "含有\"的 # 路径"),
        ("./assets#1\t# note", "./assets#1"),
    ] {
        assert_eq!(
            option(&format!(
                "\u{feff}---\r\ntypora-copy-images-to: {raw}\r\n...\r\n"
            ))
            .as_deref(),
            Some(expected)
        );
    }
    for invalid in [
        "|",
        "# Empty",
        "*dir",
        "'open",
        "\"x\"trailing",
        "\"bad\\nvalue\"",
        "one\ntypora-copy-images-to: upload",
    ] {
        assert_eq!(
            option(&format!("---\ntypora-copy-images-to: {invalid}\n---\n")),
            None
        );
    }
    assert_eq!(option("---\n  typora-copy-images-to: nested\n---"), None);
    assert_eq!(option("---\ntypora-copy-images-to: unclosed"), None);
    pass("quoted_yaml_image_paths_comments_and_invalid_directives");
    let mut prefs = Prefs::default();
    prefs.set("locale", "简体中文");
    prefs.set("toolbar", true);
    prefs.save()?;
    let loaded = Prefs::load(false);
    assert!(loaded.zh() && loaded.on("toolbar"));
    storage::remember(&path, true);
    storage::remember(&picture, false);
    storage::remember(&path, true);
    assert_eq!(storage::recent(), vec![path.clone()]);
    pass("preferences_and_recents");
    let first = path.parent().unwrap().join("2023");
    let next = first.with_file_name("2024");
    fs::create_dir_all(&first)?;
    storage::remember(&first, true);
    storage::set_pinned(&first, true)?;
    storage::remember(&path, true);
    assert_eq!(storage::recent_and_pinned(), [first.clone(), path.clone()]);
    storage::move_new(&first, &next)?;
    storage::update_recents(&first, Some(&next));
    assert_eq!(storage::pinned(), std::slice::from_ref(&next));
    storage::clear_recent(false)?;
    assert!(storage::recent().is_empty());
    assert_eq!(storage::pinned(), std::slice::from_ref(&next));
    storage::remember(&next, true);
    storage::remove_recent(&next)?;
    assert!(storage::recent_and_pinned().is_empty());
    storage::set_pinned(&next, true)?;
    storage::clear_recent(true)?;
    assert!(storage::pinned().is_empty() && next.is_dir());
    pass("pinned_folders_independent_clear_move_and_remove");
    for (encoding, content) in [
        ("UTF-16LE", "\u{feff}# 中文 🎈\r\n"),
        ("UTF-16BE", "\u{feff}# 分类\n"),
        ("GB18030", "# 故事\r\n听见不远处的风。\n"),
        ("Big5", "繁體中文"),
        ("Shift_JIS", "日本語"),
        ("EUC-KR", "안녕하세요"),
        ("windows-1252", "Crème brûlée"),
        ("ISO-8859-1", "Ångström"),
    ] {
        let encoded = storage::encode_text(content, encoding)?;
        let original = root.join(format!("{encoding}.md"));
        fs::write(&original, &encoded)?;
        let mut file = FileState::new();
        let auto = encoding.starts_with("UTF-16") || encoding == "GB18030";
        let mut doc = file.load_as(&original, (!auto).then_some(encoding))?;
        assert_eq!(doc.disk_text(), content);
        assert_eq!(file.encoding, encoding);
        doc.to(doc.len(), false);
        doc.insert("abc");
        file.save(&mut doc, &original, false)?;
        assert_eq!(
            fs::read(&original)?,
            storage::encode_text(&format!("{content}abc"), encoding)?
        );
        if encoding == "windows-1252" {
            doc.insert("中文🦀");
            let saved = fs::read(&original)?;
            assert!(file.save(&mut doc, &original, false).is_err() && doc.dirty());
            assert_eq!(fs::read(&original)?, saved);
        }
    }
    pass("unicode_and_legacy_encodings_retain_bytes");
    mac::call("initialize", json!({}));
    let mut file = FileState::new();
    let mut doc = file.load(&path)?;
    let before = doc.disk_text();
    let ok = mac::call("version", json!({"path":path})).as_bool() == Some(true);
    doc.insert("edit");
    file.save(&mut doc, &path, false)?;
    let earlier = mac::call("versions", json!({"path":path}));
    let content: Vec<_> = earlier
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| v["path"].as_str())
        .filter_map(|p| fs::read_to_string(p).ok())
        .collect();
    println!(
        "version store available={ok}, historical copies={}",
        content.len()
    );
    assert!(content.contains(&before));
    pass("restore_previous_saved_version");
    storage_cases::exercise(&root)?;
    Ok(())
}
