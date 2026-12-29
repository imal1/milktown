use super::*;
use crate::parity::files_picker::without_save_panel;
use milktown::storage;
use std::collections::BTreeSet;

pub(super) fn run(h: &mut Harness, home: &Path) -> anyhow::Result<()> {
    without_save_panel(h, |h| check(h, home, true))?;
    h.pass("plain_compare_recovers_the_untitled_draft_and_writing_caret_on_the_normal_file_check");
    h.pass("plain_compare_recovers_the_reverse_writing_selection_after_scrolling_and_copying");
    without_save_panel(h, |h| check(h, home, false))?;
    h.pass("plain_compare_respects_disabled_recovery_and_leaves_the_draft_untitled");
    Ok(())
}

fn check(h: &mut Harness, home: &Path, enabled: bool) -> anyhow::Result<()> {
    let directory = home.join("Recovery");
    fs::create_dir_all(&directory)?;
    let copies = || -> std::io::Result<BTreeSet<PathBuf>> {
        fs::read_dir(&directory)?
            .map(|file| file.map(|f| f.path()))
            .collect()
    };
    let before = copies()?;
    let prefix = format!("# 核对\r\n\r\n{}未保存", "段落 🍃  \n\n".repeat(35));
    let draft = format!("{prefix}的草稿后文");
    let mut windows = Vec::new();
    for selected in ["", "草稿"] {
        for compare in [false, true] {
            open(h, Start::Blank)?;
            h.act("set:autoSave:true");
            h.act(&format!("set:recovery:{enabled}"));
            h.text(&format!("{prefix}的后文"));
            h.key("left");
            h.key("left");
            h.text("草稿");
            if !selected.is_empty() {
                h.key("shift-left");
                h.key("shift-left");
            }
            assert_eq!(h.selected(), selected);
            if compare {
                h.key("cmd-alt-/");
                scroll(h, 800., 300., -10_000.);
                selection::drag(h, 0, "# 核对".len());
                mac::clipboard("未复制", None);
                h.key("cmd-c");
                assert_eq!(mac::call("paste", json!({}))["text"], "# 核对");
            }
            // Headless windows only run the file watcher on an explicit tick.
            // Drawing the first frame can already take a full check interval.
            assert_eq!(
                copies()?,
                before,
                "draft was backed up before the normal file check"
            );
            windows.push((h.win, compare, selected));
        }
    }

    // Let the same file check run for each window, past the auto-save delay.
    std::thread::sleep(Duration::from_millis(960));
    assert_eq!(
        copies()?,
        before,
        "draft was backed up before the first tick"
    );
    for (win, compare, selected) in windows {
        h.win = win;
        let before = copies()?;
        h.apply(|ed, w, cx| ed.tick(w, cx));
        h.draw();
        h.apply(|ed, _, _| {
            assert_eq!(ed.plain_pages().is_some(), compare);
            assert!(ed.active_dialog().is_none() && ed.file.path.is_none() && ed.doc.dirty());
        });
        let current = copies()?;
        if !enabled {
            assert_eq!(
                current, before,
                "draft was backed up with recovery disabled"
            );
            if compare {
                h.key("escape");
                assert_eq!(copies()?, before);
            }
            assert_eq!(h.source(), draft);
            assert_eq!(h.selected(), selected);
            assert!(
                h.apply(|ed, _, _| ed.file.path.is_none() && ed.is_checked("set:recovery:false"))
            );
            continue;
        }
        let mut new = current.difference(&before);
        let path = new.next().expect("missing draft on the first file check");
        assert!(new.next().is_none());
        let record = storage::read_json(path).expect("invalid recovery file");
        open(h, Start::Recovered(path.clone(), record))?;
        assert!(h.apply(|ed, _, _| ed.file.path.is_none() && ed.doc.dirty()));
        assert_eq!(h.source(), draft);
        assert_eq!(h.selected(), selected);
        if selected.is_empty() {
            assert_eq!(
                h.apply(|ed, _, _| ed.doc.cursor()),
                prefix.len() + "的草稿".len()
            );
            h.text("！");
            assert_eq!(h.source(), format!("{prefix}的草稿！后文"));
        } else {
            // Extending from the active end must include the previous character.
            h.key("shift-left");
            assert_eq!(h.selected(), "的草稿");
            h.text("！");
            assert_eq!(h.source(), format!("{prefix}！后文"));
        }
    }
    Ok(())
}
