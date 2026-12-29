use super::*;

fn checked_views(h: &mut Harness) -> Vec<&'static str> {
    h.apply(|ed, _, _| {
        ["source", "plain-compare"]
            .into_iter()
            .filter(|id| ed.is_checked(id))
            .collect()
    })
}

fn activate(h: &mut Harness, window: WindowHandle<Editor>) {
    h.win = window;
    h.apply(|_, w, _| w.activate_window());
    h.draw();
    assert_eq!(
        h.cx.update(|cx| cx.active_window().unwrap().window_id()),
        window.window_id()
    );
}

pub(super) fn run(h: &mut Harness, home: &Path) -> anyhow::Result<()> {
    open(h, Start::Blank)?;
    h.text("# 菜单");
    let (_, _, view) = menus::MAIN.iter().find(|(_, zh, _)| *zh == "显示").unwrap();
    let entry = view
        .iter()
        .find(|item| item.zh == "原文对照")
        .expect("显示 → 原文对照");
    assert_eq!(menus::shortcut_label(entry), "⌥⌘/");
    h.cx.update_window(h.win.into(), |_, w, cx| {
        w.dispatch_action(Box::new(menus::Command::from(entry.id)), cx);
    })?;
    h.draw();
    h.apply(|ed, _, _| {
        let (preview, source) = ed.plain_pages().unwrap();
        assert_eq!(preview.page.rows[0].projection.text, "菜单");
        assert_eq!(source.page.rows[0].projection.text, "# 菜单");
    });
    h.key("cmd-alt-/");
    assert!(h.apply(|ed, _, _| ed.plain_pages().is_none()));
    h.pass("plain_compare_view_menu_and_shortcut_toggle_the_same_pages");

    open(h, Start::Blank)?;
    h.key("cmd-/");
    h.text("# **纸鸢**\n\n等");
    h.apply(|ed, w, cx| {
        ed.replace_and_mark_text_in_range(None, "风来", Some(1..1), w, cx);
        assert!(ed.marked_text_range(w, cx).is_some());
    });
    h.draw();
    h.key("cmd-alt-/");
    h.apply(|ed, w, cx| {
        let (preview, source) = ed.plain_pages().expect("从源码模式直接进入原文对照");
        assert_eq!(preview.page.rows[0].projection.text, "纸鸢");
        assert_eq!(source.page.rows[0].projection.text, "# **纸鸢**");
        for pane in [preview, source] {
            assert_eq!(pane.page.rows.last().unwrap().projection.text, "等风来");
        }
        assert!(ed.marked_text_range(w, cx).is_none());
    });
    h.key("escape");
    assert_eq!(h.source(), "# **纸鸢**\n\n等风来");
    h.apply(|ed, _, _| {
        assert!(ed.plain_pages().is_none());
        assert_eq!(ed.page.rows[0].projection.text, "纸鸢");
    });
    h.text("归");
    assert_eq!(h.source(), "# **纸鸢**\n\n等风归来");
    h.key("cmd-z");
    assert_eq!(h.source(), "# **纸鸢**\n\n等风来");
    h.key("cmd-z");
    assert_eq!(h.source(), "# **纸鸢**\n\n等");
    h.pass("plain_compare_from_source_finishes_composition_and_esc_returns_to_writing");

    open(h, Start::Blank)?;
    let first = h.win;
    activate(h, first);
    h.key("cmd-/");
    h.text("# **纸鸢**\n\n等");
    h.key("shift-left");
    assert_eq!(h.selected(), "等");
    h.act(entry.id);
    assert_eq!(checked_views(h), ["plain-compare"]);
    open(h, Start::Blank)?;
    let second = h.win;
    activate(h, second);
    assert!(checked_views(h).is_empty());
    h.key("cmd-/");
    assert_eq!(checked_views(h), ["source"]);
    activate(h, first);
    assert_eq!(checked_views(h), ["plain-compare"]);
    h.key("cmd-alt-/");
    assert!(checked_views(h).is_empty());
    assert_eq!(h.selected(), "等");
    h.text("盼");
    assert_eq!(h.source(), "# **纸鸢**\n\n盼");
    activate(h, second);
    assert_eq!(checked_views(h), ["source"]);
    assert_eq!(h.source(), "");
    h.pass("plain_compare_menu_checks_follow_the_active_window_and_leave_source_selection_intact");

    let path = home.join("对照菜单.md");
    fs::write(&path, "# 昨日")?;
    assert_eq!(mac::call("version", json!({"path":path})), true);
    fs::write(&path, "# 今日")?;
    open(h, Start::Path(path.clone()))?;
    h.key("cmd-/");
    assert!(h.apply(|ed, _, _| !ed.disabled("history") && !ed.disabled(entry.id)));
    h.act("history");
    for key in ["cmd-alt-/", "cmd-/"] {
        h.key(key);
        h.apply(|ed, _, _| {
            assert_eq!(ed.active_dialog().unwrap().0, "history");
            assert!(ed.plain_pages().is_none());
            assert!(ed.disabled(entry.id));
        });
        assert!(checked_views(h).is_empty());
    }
    h.key("escape");
    assert_eq!(checked_views(h), ["source"]);
    h.act(entry.id);
    assert!(h.apply(|ed, _, _| ed.disabled("history") && !ed.disabled(entry.id)));
    h.act("history");
    assert_eq!(checked_views(h), ["plain-compare"]);
    assert!(h.apply(|ed, _, _| ed.active_dialog().is_none()));
    h.key("cmd-alt-/");
    assert!(checked_views(h).is_empty());
    assert!(!h.apply(|ed, _, _| ed.doc.dirty()));
    assert_eq!(h.source(), "# 今日");
    assert_eq!(fs::read_to_string(path)?, "# 今日");
    h.pass("plain_compare_version_preview_and_editable_source_never_overlap");

    let part = "long/".repeat(720);
    let link = format!("[纸鸢](https://example.org/{part}target/{part})");
    let middle = link.find("target").unwrap();
    open(h, Start::Text(link.clone()))?;
    h.key("cmd-/");
    let top = h.apply(|ed, _, _| ed.page.row_at(middle).unwrap().range().start);
    let line_y = |h: &mut Harness, at: usize| {
        h.apply(|ed, w, cx| {
            let pos = ed.doc.to_utf16(at);
            let bounds = ed
                .bounds_for_range(pos..pos, Bounds::default(), w, cx)
                .unwrap();
            f32::from(bounds.origin.y)
        })
    };
    let dy = line_y(h, top) - 28.;
    scroll(h, 450., 250., dy);
    assert!(
        (line_y(h, top) - 28.).abs() < 0.1,
        "top source row {}",
        line_y(h, top)
    );
    assert!(line_y(h, 0) < 0.);
    h.act(entry.id);
    h.apply(|ed, _, _| {
        let (_, source) = ed.plain_pages().unwrap();
        let rect = source.screen(source.page.caret(top));
        assert!((rect.y - 28.).abs() < 0.1, "expected y=28, got {}", rect.y);
        assert!(rect.intersects(source.area));
    });
    h.key("cmd-alt-/");
    h.text("前");
    assert_eq!(h.source(), format!("前{link}"));
    h.pass("plain_compare_from_source_preserves_top_url_line_with_offscreen_caret");

    open(h, Start::Text(link.clone()))?;
    h.key("cmd-/");
    h.act(&format!("goto:{middle}"));
    let y = line_y(h, middle);
    assert!((30.0..700.0).contains(&y));
    h.key("cmd-alt-/");
    for width in [960., 1220., 850., 1100.] {
        resize(h, width);
        h.apply(|ed, _, _| {
            let (_, source) = ed.plain_pages().unwrap();
            let rect = source.screen(source.page.caret(middle));
            assert!((rect.y - y).abs() < 0.1, "expected y={y}, got {}", rect.y);
            assert!(rect.intersects(source.area));
        });
    }
    h.key("escape");
    h.text("new-");
    assert_eq!(h.source(), link.replace("target", "new-target"));
    h.pass("plain_compare_from_source_keeps_wrapped_url_caret_in_the_markdown_pane");
    Ok(())
}
