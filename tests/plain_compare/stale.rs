use super::*;

fn check_snapshot(h: &mut Harness, expected: &str) {
    h.apply(|ed, _, _| {
        let (preview, source) = ed.plain_pages().unwrap();
        for pane in [preview, source] {
            assert_eq!(pane.page.rows[0].projection.text, expected);
        }
    });
}

pub(super) fn check_return(h: &mut Harness) {
    h.apply(|ed, _, _| {
        assert!(ed.plain_pages().is_none() && !ed.modes.source);
        assert_eq!(
            ed.visible_notice(),
            Some(ed.prefs.tr(
                "Document changed. Editing position updated.",
                "文稿已更改，编辑位置已更新。"
            ))
        );
    });
}

pub(super) fn replace_on_disk(h: &mut Harness, path: &Path, text: &str) -> anyhow::Result<()> {
    let replacement = path.with_extension("tmp");
    fs::write(&replacement, text)?;
    fs::rename(replacement, path)?;
    std::thread::sleep(Duration::from_millis(740));
    h.apply(|ed, w, cx| ed.tick(w, cx));
    h.draw();
    assert_eq!(h.source(), text);
    Ok(())
}

pub(super) fn run(h: &mut Harness, home: &Path) -> anyhow::Result<()> {
    open(h, Start::Blank)?;
    h.text("正在核对");
    h.key("shift-left");
    h.key("shift-left");
    assert_eq!(h.selected(), "核对");
    mac::call(
        "copy",
        json!({"text":"粘贴", "html":"<strong>粘贴</strong>", "markdown":null}),
    );
    h.key("cmd-v");
    assert_eq!(h.source(), "正在核对");
    h.key("cmd-alt-/");
    let deadline = Instant::now() + Duration::from_secs(8);
    while h.source() == "正在核对" && Instant::now() < deadline {
        mac::call("pump", json!({"seconds":0.02}));
        h.apply(|ed, w, cx| ed.tick(w, cx));
        h.draw();
    }
    assert_eq!(h.source(), "正在**粘贴**");
    check_snapshot(h, "正在核对");
    h.key("cmd-alt-/");
    check_return(h);
    assert!(h.selected().is_empty());
    h.text("完");
    assert_eq!(h.source(), "正在**粘贴**完");
    h.key("cmd-z");
    assert_eq!(h.source(), "正在**粘贴**");
    h.key("cmd-z");
    assert_eq!(h.source(), "正在核对");
    assert_eq!(h.selected(), "核对");
    h.pass("plain_compare_toggle_after_pending_rich_paste_keeps_latest_position_and_undo");

    let path = home.join("外部重载.md");
    let original = "今日北京大雨";
    fs::write(&path, original)?;
    open(h, Start::Path(path.clone()))?;
    h.key("cmd-down");
    h.key("shift-left");
    h.key("shift-left");
    assert_eq!(h.selected(), "大雨");
    h.key("cmd-alt-/");
    replace_on_disk(h, &path, original)?;
    h.key("cmd-alt-/");
    h.apply(|ed, _, _| {
        assert_eq!(
            ed.visible_notice(),
            Some(ed.prefs.tr("Reloaded from disk", "已载入外部修改"))
        );
        assert!(ed.doc.sel.head < ed.doc.sel.anchor);
    });
    assert_eq!(h.selected(), "大雨");
    h.pass("plain_compare_identical_reload_retains_selection_without_position_warning");

    h.key("cmd-alt-/");
    // After shrinking then growing, the original range would also replace “转”.
    replace_on_disk(h, &path, "明日北京晴")?;
    replace_on_disk(h, &path, "明日北京晴转多云")?;
    check_snapshot(h, original);
    h.key("escape");
    check_return(h);
    assert_eq!(h.selected(), "晴");
    assert!(h.apply(|ed, _, _| ed.doc.sel.head < ed.doc.sel.anchor && !ed.doc.dirty()));
    h.text("雨");
    assert_eq!(h.source(), "明日北京雨转多云");
    h.key("cmd-alt-/");
    check_snapshot(h, "明日北京雨转多云");
    h.key("escape");
    assert_eq!(fs::read_to_string(&path)?, "明日北京晴转多云");
    h.pass("plain_compare_escape_after_external_reloads_keeps_latest_reverse_selection");
    Ok(())
}
