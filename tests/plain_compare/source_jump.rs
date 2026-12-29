use super::*;

pub(super) fn run(h: &mut Harness, home: &Path) -> anyhow::Result<()> {
    let path = home.join("重载切源码.md");
    fs::write(&path, "# 预报\n\n海边大雨")?;
    open(h, Start::Path(path.clone()))?;
    h.key("cmd-down");
    h.key("shift-left");
    h.key("shift-left");
    assert_eq!(h.selected(), "大雨");
    h.key("cmd-alt-/");
    // Shrink the selection to one character, then make both old offsets valid again.
    stale::replace_on_disk(h, &path, "# 实况\n\n海边晴")?;
    let latest = "# 实况\n\n海边晴转阴";
    stale::replace_on_disk(h, &path, latest)?;
    h.apply(|ed, _, _| {
        let (_, source) = ed.plain_pages().unwrap();
        assert_eq!(source.page.rows[0].projection.text, "# 预报");
    });
    h.key("cmd-/");
    h.apply(|ed, _, _| {
        assert!(ed.is_checked("source") && !ed.is_checked("plain-compare"));
        assert_eq!(ed.page.rows[0].projection.text, "# 实况");
        assert_eq!(
            ed.visible_notice(),
            Some(ed.prefs.tr(
                "Document changed. Editing position updated.",
                "文稿已更改，编辑位置已更新。"
            ))
        );
        assert!(ed.doc.sel.head < ed.doc.sel.anchor && !ed.doc.dirty());
    });
    assert_eq!(h.selected(), "晴");
    h.text("雨");
    assert_eq!(h.source(), "# 实况\n\n海边雨转阴");
    h.key("cmd-z");
    assert_eq!(h.source(), latest);
    assert!(h.apply(|ed, _, _| !ed.doc.dirty() && ed.disabled("undo")));
    assert_eq!(fs::read_to_string(path)?, latest);
    h.pass("plain_compare_source_after_reload_warns_and_uses_the_latest_reverse_selection");

    let draft = "# 计划\n\n去看星星";
    for (key, source) in [("cmd-/", true), ("escape", false), ("cmd-alt-/", false)] {
        open(h, Start::Blank)?;
        h.text(draft);
        h.key("shift-left");
        h.key("shift-left");
        assert_eq!(h.selected(), "星星");
        h.key("cmd-alt-/");
        let point = selection::source_point(h, "# ".len());
        h.click(point.x.into(), point.y.into(), false);
        assert!(h.apply(|ed, _, _| ed.is_checked("plain-compare") && ed.disabled("copy")));
        h.key(key);
        h.apply(|ed, _, _| {
            assert!(ed.plain_pages().is_none() && !ed.is_checked("plain-compare"));
            assert_eq!(ed.is_checked("source"), source);
            assert_eq!(
                ed.page.rows[0].projection.text,
                if source { "# 计划" } else { "计划" }
            );
            assert!(ed.doc.sel.head < ed.doc.sel.anchor && ed.doc.dirty());
        });
        assert_eq!(h.selected(), "星星");
        h.text("月亮");
        assert_eq!(h.source(), "# 计划\n\n去看月亮");
        h.key("cmd-z");
        assert_eq!(h.source(), draft);
        h.key("cmd-z");
        assert_eq!(h.source(), "");
        assert!(!h.apply(|ed, _, _| ed.doc.dirty()));
    }
    h.pass("plain_compare_empty_click_keeps_reverse_draft_selection_and_undo_on_all_three_exits");

    let path = home.join("只读切源码.md");
    let saved = "# 计划\r\n\r\n等风来";
    fs::write(&path, saved)?;
    open(h, Start::Path(path.clone()))?;
    h.key("cmd-down");
    h.key("left");
    h.act("readonly");
    h.key("cmd-alt-/");
    h.apply(|ed, _, _| {
        assert!(ed.is_checked("plain-compare") && !ed.is_checked("source"));
        assert!(!ed.disabled("source"));
    });
    h.key("cmd-/");
    h.apply(|ed, _, _| {
        assert!(ed.is_checked("source") && !ed.is_checked("plain-compare"));
        assert!(ed.is_checked("readonly") && ed.disabled("save"));
        assert_eq!(ed.page.rows[0].projection.text, "# 计划");
    });
    h.text("不可写");
    assert_eq!(h.source(), saved);
    assert!(!h.apply(|ed, _, _| ed.doc.dirty()));
    h.act("readonly");
    h.text("吹");
    assert_eq!(h.source(), "# 计划\r\n\r\n等风吹来");
    h.key("cmd-z");
    assert_eq!(h.source(), saved);
    assert!(h.apply(|ed, _, _| !ed.doc.dirty() && ed.disabled("undo")));
    assert_eq!(fs::read(&path)?, saved.as_bytes());
    h.pass("plain_compare_source_command_keeps_readonly_file_and_caret_intact");
    Ok(())
}
