use super::*;
use crate::parity::files_picker::without_save_panel;

fn poll(h: &mut Harness) {
    h.apply(|ed, w, cx| ed.tick(w, cx));
    h.draw();
}

fn wait_for_autosave(h: &mut Harness) {
    std::thread::sleep(Duration::from_millis(960));
    poll(h);
}

pub(super) fn run(h: &mut Harness, home: &Path) -> anyhow::Result<()> {
    for compare in [false, true] {
        let path = home.join(if compare {
            "对照自动保存.md"
        } else {
            "写作自动保存.md"
        });
        let disk = "# 草稿  \r\n\r\n今日";
        let saved = "# 草稿  \r\n\r\n今日大雨";
        fs::write(&path, disk)?;
        open(h, Start::Path(path.clone()))?;
        h.act("set:autoSave:true");
        h.key("cmd-down");
        // Enter partway through the idle delay. The first check should save
        // on the original schedule even if the window took a while to draw.
        h.text("大");
        std::thread::sleep(Duration::from_millis(380));
        h.text("雨");
        h.key("shift-left");
        h.key("shift-left");
        std::thread::sleep(Duration::from_millis(380));
        if compare {
            h.key("cmd-alt-/");
            selection::drag(h, 0, "# 草稿".len());
        }
        assert_eq!(fs::read_to_string(&path)?, disk);
        assert!(h.apply(|ed, _, _| ed.doc.dirty()));
        std::thread::sleep(Duration::from_millis(740));
        assert_eq!(fs::read_to_string(&path)?, disk);
        poll(h);
        assert_eq!(fs::read_to_string(&path)?, saved);
        if compare {
            h.key("cmd-c");
            assert_eq!(mac::call("paste", json!({}))["text"], "# 草稿");
            h.key("escape");
        }
        assert_eq!(h.source(), saved);
        assert_eq!(h.selected(), "大雨");
        h.apply(|ed, _, _| {
            assert!(ed.plain_pages().is_none() && !ed.is_checked("source"));
            assert!(ed.doc.sel.head < ed.doc.sel.anchor && !ed.doc.dirty());
            assert!(ed.visible_notice().is_none());
        });
        // Let another file check become due, then deliver it with fresh input
        // in one GPUI update, before rendering can consume the idle delay.
        std::thread::sleep(Duration::from_millis(740));
        h.apply(|ed, w, cx| {
            ed.replace_text_in_range(None, "晴", w, cx);
            if compare {
                ed.command("plain-compare", w, cx);
            }
            ed.tick(w, cx);
        });
        h.draw();
        assert_eq!(fs::read_to_string(&path)?, saved);
        assert!(h.apply(|ed, _, _| ed.plain_pages().is_some() == compare && ed.doc.dirty()));
        if compare {
            h.key("escape");
        }
        assert_eq!(h.source(), "# 草稿  \r\n\r\n今日晴");
        h.key("cmd-z");
        assert_eq!(h.source(), saved);
        assert!(!h.apply(|ed, _, _| ed.doc.dirty()));
    }
    h.pass("plain_compare_autosaves_on_the_writing_schedule_and_keeps_the_reverse_selection");

    for (file, readonly) in [("停用自动保存.md", false), ("只读自动保存.md", true)] {
        let path = home.join(file);
        fs::write(&path, "原稿")?;
        open(h, Start::Path(path.clone()))?;
        h.act(if readonly {
            "set:autoSave:true"
        } else {
            "set:autoSave:false"
        });
        h.key("cmd-down");
        h.text("，待审");
        if readonly {
            h.act("readonly");
        }
        for compare in [false, true] {
            if compare {
                h.key("cmd-alt-/");
            }
            wait_for_autosave(h);
            assert_eq!(fs::read_to_string(&path)?, "原稿", "{file}");
            assert_eq!(h.source(), "原稿，待审");
            h.apply(|ed, _, _| {
                assert_eq!(ed.plain_pages().is_some(), compare);
                assert!(ed.doc.dirty() && ed.active_dialog().is_none());
                assert!(ed.visible_notice().is_none(), "{file}");
            });
        }
        h.key("cmd-alt-/");
        assert_eq!(fs::read_to_string(&path)?, "原稿");
        if readonly {
            assert!(h.apply(|ed, _, _| ed.is_checked("readonly") && ed.disabled("save")));
            h.act("readonly");
        }
        h.key("cmd-s");
        assert_eq!(fs::read_to_string(&path)?, "原稿，待审");
    }
    h.pass("plain_compare_keeps_unsaved_edits_in_memory_with_autosave_off_or_readonly_on");

    let path = home.join("异步粘贴自动保存.md");
    let snapshot = "今日预报";
    let latest = "今日**实况**";
    fs::write(&path, "今日")?;
    open(h, Start::Path(path.clone()))?;
    h.act("set:autoSave:true");
    h.key("cmd-down");
    h.text("预报");
    h.key("shift-left");
    h.key("shift-left");
    mac::call(
        "copy",
        json!({"text":"实况", "html":"<strong>实况</strong>", "markdown":null}),
    );
    h.key("cmd-v");
    assert_eq!(h.source(), snapshot);
    h.key("cmd-alt-/");
    selection::drag(h, 0, snapshot.len());
    let deadline = Instant::now() + Duration::from_secs(8);
    while h.source() == snapshot && Instant::now() < deadline {
        mac::call("pump", json!({"seconds":0.02}));
        poll(h);
    }
    assert_eq!(h.source(), latest);
    wait_for_autosave(h);
    assert_eq!(fs::read_to_string(&path)?, latest);
    h.apply(|ed, _, _| {
        let (preview, source) = ed.plain_pages().unwrap();
        for pane in [preview, source] {
            assert_eq!(pane.page.rows[0].projection.text, snapshot);
        }
    });
    h.key("cmd-c");
    assert_eq!(mac::call("paste", json!({}))["text"], snapshot);
    h.key("escape");
    stale::check_return(h);
    assert_eq!(h.source(), latest);
    assert!(!h.apply(|ed, _, _| ed.doc.dirty()));
    h.text("！");
    assert_eq!(h.source(), "今日**实况**！");
    h.pass("plain_compare_autosaves_the_completed_paste_while_copying_the_entry_snapshot");

    without_save_panel(h, |h| cancel_conflict(h, home))?;
    h.pass("plain_compare_cancelling_the_disk_conflict_keeps_both_edits_and_pauses_autosave");
    Ok(())
}

fn cancel_conflict(h: &mut Harness, home: &Path) -> anyhow::Result<()> {
    let path = home.join("自动保存冲突.md");
    let draft = "今日大雨";
    let external = "明日晴转多云";
    fs::write(&path, "今日")?;
    open(h, Start::Path(path.clone()))?;
    h.act("set:autoSave:true");
    h.key("cmd-down");
    h.text("大雨");
    h.key("shift-left");
    h.key("shift-left");
    h.key("cmd-alt-/");
    selection::drag(h, 0, "今日".len());
    fs::write(&path, external)?;
    wait_for_autosave(h);
    let check_prompt = |h: &mut Harness| {
        h.apply(|ed, _, _| {
            assert_eq!(
                ed.active_dialog(),
                Some((
                    "conflict",
                    ed.prefs
                        .tr("This file changed on disk", "磁盘上的文件已被修改")
                ))
            );
        });
    };
    check_prompt(h);
    assert_eq!(h.source(), draft);
    assert_eq!(fs::read_to_string(&path)?, external);
    h.key("escape");
    assert!(h.apply(|ed, _, _| ed.active_dialog().is_none() && ed.plain_pages().is_some()));
    h.key("cmd-c");
    assert_eq!(mac::call("paste", json!({}))["text"], "今日");
    wait_for_autosave(h);
    assert!(h.apply(|ed, _, _| ed.active_dialog().is_none() && ed.doc.dirty()));
    assert_eq!(h.source(), draft);
    assert_eq!(fs::read_to_string(&path)?, external);
    h.key("escape");
    assert_eq!(h.selected(), "大雨");
    h.key("cmd-s");
    check_prompt(h);
    h.key("escape");
    assert_eq!(h.source(), draft);
    assert_eq!(fs::read_to_string(&path)?, external);
    Ok(())
}
