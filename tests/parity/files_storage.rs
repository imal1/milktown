//! Public storage and launch behavior. The caller sets a private support root.
use super::{FileState, Prefs, fs, io, json, pass, storage};
use milktown::editor::initial_path;
use std::path::Path;

pub(super) fn private_home(home: &Path) -> anyhow::Result<()> {
    let notes = home.join("notes");
    fs::create_dir(&notes)?;
    let mut prefs = Prefs::default();
    prefs.set("launch", "Custom");
    prefs.set("launchFolder", "  ~/notes  ");
    assert_eq!(initial_path(&prefs), Some(notes.clone()));
    assert_eq!(
        storage::local_path("~/notes/image.png", None, None),
        Some(notes.join("image.png"))
    );
    assert!(storage::local_path("#anchor", None, None).is_none());
    assert_eq!(
        storage::image_root(
            [
                "---",
                &format!("typora-root-url: {}", notes.display()),
                "---"
            ]
            .into_iter(),
            None,
        ),
        Some(notes.canonicalize()?)
    );
    Ok(())
}

pub(super) fn exercise(root: &Path) -> anyhow::Result<()> {
    let folder = root.join("启动");
    fs::create_dir(&folder)?;
    let first = folder.join("最近.md");
    let other = root.join("另一目录");
    fs::create_dir(&other)?;
    fs::write(&first, "磁盘")?;
    let mut prefs = Prefs::default();
    storage::remember(&first, true);
    prefs.set("launch", "Folder");
    assert_eq!(initial_path(&prefs), Some(folder.clone()));
    storage::remember(&other, true);
    assert_eq!(initial_path(&prefs), Some(other.clone()));
    prefs.set("launch", "Recent");
    assert_eq!(initial_path(&prefs), Some(first.clone()));
    prefs.set("launch", "Blank");
    assert!(initial_path(&prefs).is_none());
    assert_eq!(
        storage::set_pinned(&first, true).unwrap_err().kind(),
        io::ErrorKind::NotADirectory
    );
    storage::set_pinned(&folder, true)?;
    storage::update_recents(&folder, None);
    assert_eq!(storage::recent_and_pinned(), [other]);
    assert_eq!(fs::read_to_string(&first)?, "磁盘");
    pass("launch_policies_choose_files_or_folders_and_forgetting_folder_removes_descendants");

    let recovery = root.join("Recovery");
    let retired = recovery.join("old.json");
    fs::write(recovery.join("unfinished.tmp"), b"{}")?;
    fs::write(recovery.join("unreadable.json"), b"{")?;
    storage::write_json(
        &retired,
        &json!({
            "path": null,
            "text": "abc\r\n旧草稿",
            "caret": 2,
            "stamp": null
        }),
    )?;
    let mut rows = storage::recoveries();
    assert_eq!(rows.len(), 1);
    let (path, record) = rows.pop().unwrap();
    fs::remove_file(&path)?;
    let (mut draft, mut text) = FileState::restore(path, record);
    assert_eq!(text.source(), "abc\r\n旧草稿");
    assert_eq!(text.cursor(), 2);
    assert!(text.selected().is_empty());
    text.insert("!");
    draft.checkpoint(&text)?;
    assert!(retired.is_file());
    draft.discard();
    assert!(storage::recoveries().is_empty());
    pass("legacy_draft_without_anchor_survives_recovery_file_removal_and_invalid_siblings");

    let mut state = FileState::default();
    let mut doc = state.load(&first)?;
    doc.insert("更新");
    state.checkpoint(&doc)?;
    let item = storage::read_json(&state.recovery).unwrap();
    let (mut restored, mut edited) = FileState::restore(state.recovery, item);
    let renamed = folder.join("已移动.md");
    fs::rename(&first, &renamed)?;
    assert_eq!(restored.moved_to(), Some(renamed.canonicalize()?));
    restored.relink(renamed.canonicalize()?);
    assert!(
        restored
            .save(&mut edited, &renamed.join("无效.md"), false)
            .is_err()
    );
    assert_eq!(fs::read_to_string(&renamed)?, "磁盘");
    assert!(edited.dirty() && restored.recovery.is_file());
    restored.save(&mut edited, &renamed, false)?;
    assert_eq!(fs::read_to_string(&renamed)?, "更新磁盘");
    assert!(!restored.recovery.exists());
    pass("restored_file_tracks_same_volume_move_and_failed_save_as_preserves_recovery");

    let invalid = folder.join("无效编码.md");
    fs::write(&invalid, [0xff, 0xfe, 0x61])?;
    assert_eq!(
        storage::read_document(&invalid, None).unwrap_err().kind(),
        io::ErrorKind::InvalidData
    );
    assert!(storage::read_document(&invalid, Some("not-an-encoding")).is_err());
    fs::write(&invalid, [0x81])?;
    assert!(storage::read_document(&invalid, Some("Shift_JIS")).is_err());
    assert_eq!(fs::read(&invalid)?, [0x81]);
    pass("odd_utf16_and_incomplete_shift_jis_remain_untouched_on_decode_failure");
    Ok(())
}
