use super::*;

fn copy_then_jump_after_change(h: &mut Harness, snapshot: &str, latest: &str) {
    h.apply(|ed, _, _| {
        let (preview, source) = ed.plain_pages().unwrap();
        for pane in [preview, source] {
            assert_eq!(pane.page.rows[0].projection.text, snapshot);
        }
    });
    mac::clipboard("保留", None);
    h.key("cmd-c");
    assert_eq!(mac::call("paste", json!({}))["text"], snapshot);
    h.key("cmd-/");
    h.apply(|ed, _, _| {
        assert!(ed.is_checked("source") && ed.plain_pages().is_none());
        assert_eq!(ed.page.rows[0].projection.text, latest);
        assert_eq!(
            ed.visible_notice(),
            Some(ed.prefs.tr(
                "Document changed. Editing position updated.",
                "文稿已更改，编辑位置已更新。"
            ))
        );
    });
}

pub(super) fn run(h: &mut Harness, home: &Path) -> anyhow::Result<()> {
    let path = home.join("保存后切源码.md");
    let disk = "# 草稿\r\n\r\n待";
    let saved = "# 草稿\r\n\r\n待审";
    fs::write(&path, disk)?;
    open(h, Start::Path(path.clone()))?;
    h.act("set:autoSave:true");
    h.key("cmd-down");
    h.text("审");
    h.key("cmd-alt-/");
    selection::drag(h, "# 草稿".len(), "# ".len());
    assert_eq!(fs::read_to_string(&path)?, disk);
    std::thread::sleep(Duration::from_millis(960));
    h.apply(|ed, w, cx| ed.tick(w, cx));
    h.draw();
    assert_eq!(fs::read_to_string(&path)?, saved);
    h.key("cmd-/");
    assert_eq!(h.selected(), "草稿");
    h.apply(|ed, _, _| {
        assert!(ed.is_checked("source") && ed.doc.sel.head < ed.doc.sel.anchor);
        assert!(!ed.doc.dirty() && ed.visible_notice().is_none());
    });
    h.key("cmd-z");
    assert_eq!(h.source(), disk);
    assert_eq!(fs::read_to_string(path)?, saved);
    h.pass("plain_compare_source_selection_survives_autosave_and_undo_targets_previous_edit");

    let path = home.join("跨块切源码.md");
    let prefix = "开头\r\n\r\n";
    let selected = "# 标题  \r\n\n- 项目\te\u{301}\n  + **中文**\r\n\r\n末段👩🏽‍💻";
    let saved = format!("{prefix}{selected}后缀");
    fs::write(&path, &saved)?;
    open(h, Start::Path(path.clone()))?;
    h.key("cmd-down");
    h.key("shift-left");
    h.key("shift-left");
    assert_eq!(h.selected(), "后缀");
    let start = prefix.len();
    let end = start + selected.len();
    for (from, to) in [(start, end), (end, start)] {
        h.key("cmd-alt-/");
        selection::drag(h, from, to);
        h.key("cmd-/");
        assert_eq!(h.selected(), selected);
        h.apply(|ed, _, _| {
            assert!(ed.is_checked("source") && ed.plain_pages().is_none());
            assert_eq!((ed.doc.sel.anchor, ed.doc.sel.head), (from, to));
            assert!(!ed.doc.dirty() && ed.disabled("undo"));
        });
        h.text("新段落");
        assert_eq!(h.source(), "开头\r\n\r\n新段落后缀");
        h.key("cmd-z");
        assert_eq!(h.source(), saved);
        assert_eq!(h.selected(), selected);
        h.apply(|ed, _, _| {
            assert_eq!((ed.doc.sel.anchor, ed.doc.sel.head), (from, to));
            assert!(!ed.doc.dirty() && ed.disabled("undo"));
        });
    }
    assert_eq!(fs::read(path)?, saved.as_bytes());
    h.pass("plain_compare_source_replaces_and_undoes_exact_cross_block_selection_both_ways");

    let body = "前面的段落\n\n".repeat(40);
    let saved = format!("{body}# 远处\n\n正文");
    for from_source in [false, true] {
        open(h, Start::Text(saved.clone()))?;
        h.act("readonly");
        if from_source {
            h.key("cmd-/");
        }
        h.key("cmd-alt-/");
        resize(h, 680.);
        scroll(h, 360., 250., 10_000.);
        selection::drag(h, saved.len(), body.len());
        h.key("cmd-/");
        assert_eq!(h.selected(), "# 远处\n\n正文");
        h.apply(|ed, w, cx| {
            assert!(ed.is_checked("source") && ed.is_checked("readonly"));
            let pos = ed.doc.to_utf16(body.len());
            let bounds = ed
                .bounds_for_range(pos..pos, Bounds::default(), w, cx)
                .unwrap();
            assert!(
                bounds.origin.y > px(0.) && bounds.bottom() < px(700.),
                "from source {from_source}, {bounds:?}"
            );
        });
        h.text("不可修改");
        assert_eq!(h.source(), saved);
    }
    h.pass("plain_compare_source_reveals_distant_selection_in_a_readonly_document");

    let path = home.join("选区过期.md");
    fs::write(&path, "旧封面\n\n天气预报")?;
    open(h, Start::Path(path.clone()))?;
    h.key("cmd-down");
    h.key("shift-left");
    h.key("shift-left");
    assert_eq!(h.selected(), "预报");
    h.key("cmd-alt-/");
    selection::drag(h, 0, "旧封面".len());
    let latest = "新封面\n\n天气晴";
    stale::replace_on_disk(h, &path, latest)?;
    copy_then_jump_after_change(h, "旧封面", "新封面");
    assert_eq!(h.selected(), "晴");
    assert!(h.apply(|ed, _, _| ed.doc.sel.head < ed.doc.sel.anchor && !ed.doc.dirty()));
    h.text("阴");
    assert_eq!(h.source(), "新封面\n\n天气阴");
    h.key("cmd-z");
    assert_eq!(h.source(), latest);
    assert_eq!(fs::read_to_string(path)?, latest);
    h.pass("plain_compare_source_copies_snapshot_but_keeps_reloaded_reverse_selection");

    open(h, Start::Blank)?;
    let original = "今日天气";
    h.text(original);
    h.key("shift-left");
    h.key("shift-left");
    assert_eq!(h.selected(), "天气");
    mac::call(
        "copy",
        json!({"text":"实况", "html":"<strong>实况</strong>", "markdown":null}),
    );
    h.key("cmd-v");
    assert_eq!(h.source(), original);
    h.key("cmd-alt-/");
    selection::drag(h, original.len(), 0);
    let deadline = Instant::now() + Duration::from_secs(8);
    while h.source() == original && Instant::now() < deadline {
        mac::call("pump", json!({"seconds":0.02}));
        h.apply(|ed, w, cx| ed.tick(w, cx));
        h.draw();
    }
    let latest = "今日**实况**";
    assert_eq!(h.source(), latest);
    copy_then_jump_after_change(h, original, latest);
    assert!(h.selected().is_empty());
    h.text("！");
    assert_eq!(h.source(), "今日**实况**！");
    h.key("cmd-z");
    assert_eq!(h.source(), latest);
    h.key("cmd-z");
    assert_eq!(h.source(), original);
    assert_eq!(h.selected(), "天气");
    h.pass("plain_compare_source_copies_snapshot_but_keeps_caret_after_async_paste");
    Ok(())
}
