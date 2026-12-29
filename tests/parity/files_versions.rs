use super::{Harness, Start, close, dialog, hover, mac, new_window, open, wheel};
use gpui::{MouseButton, MouseDownEvent, MouseUpEvent, PlatformInput, point, px};
use milktown::storage;
use serde_json::json;
use std::{fs, path::Path};

fn save_version(path: &Path, bytes: impl AsRef<[u8]>) -> anyhow::Result<()> {
    fs::write(path, bytes)?;
    assert_eq!(mac::call("version", json!({"path":path})), true);
    Ok(())
}

pub(super) fn exercise(h: &mut Harness, home: &Path) -> anyhow::Result<()> {
    let previous = h.win;
    let root = home.join("版本操作");
    fs::create_dir(&root)?;
    let current = root.join("窄窗口.md");
    image::RgbaImage::from_pixel(32, 24, image::Rgba([24, 129, 172, 255]))
        .save(root.join("figure.png"))?;
    let common = format!("![Figure](figure.png)\n\n{}", "共同段落\n\n".repeat(40));
    let old = format!("{common}旧稿 🌿");
    let now = format!("{common}当前稿");
    save_version(
        &current,
        storage::encode_text(&format!("\u{feff}{old}"), "UTF-16BE")?,
    )?;
    fs::write(&current, &now)?;
    open(h, Start::Path(current.clone()), 640.)?;
    h.act("history");
    dialog(h, "history");
    for _ in 0..3 {
        h.apply(|ed, w, cx| ed.tick(w, cx));
        mac::call("pump", json!({"seconds":0.02}));
        h.draw();
    }
    h.click(310., 87., false);
    wheel(h, 290., 340., -258.);
    for key in ["tab", "home", "pagedown", "end", "pageup", "cmd-/"] {
        h.key(key);
    }
    h.click(48., 670., false);
    h.key("enter");
    assert_eq!(h.source(), old);
    h.text("恢复");
    assert_eq!(h.source(), format!("{common}恢复旧稿 🌿"));
    h.key("cmd-z");
    h.key("cmd-z");
    assert_eq!(h.source(), now);
    assert_eq!(fs::read_to_string(&current)?, now);
    h.pass("narrow_history_scroll_source_and_restore_utf16_to_first_change_without_writing");
    h.act("history");
    h.act("history-delete");
    hover(h, 468., 396.);
    h.click(468., 396., false);
    assert!(h.apply(|ed, _, _| ed.active_dialog().is_none()));
    assert_eq!(mac::call("versions", json!({"path": current})), json!([]));
    h.act("history");
    assert!(h.apply(|ed, _, _| ed.active_dialog().is_none()));
    assert_eq!(h.source(), now);
    assert_eq!(fs::read_to_string(&current)?, now);
    h.pass("deleting_last_snapshot_closes_history_and_preserves_current_document");
    close(h, previous);

    let dual = root.join("多版本.md");
    save_version(
        &dual,
        storage::encode_text("\u{feff}第一份\r\n", "UTF-16LE")?,
    )?;
    save_version(&dual, "\u{feff}第二份\n")?;
    fs::write(&dual, "磁盘")?;
    let rows = mac::call("versions", json!({"path":dual}));
    assert_eq!(rows.as_array().unwrap().len(), 2);
    let expected = if fs::read(rows[0]["path"].as_str().unwrap())?.starts_with(&[0xff, 0xfe]) {
        "第一份\r\n"
    } else {
        "第二份\n"
    };
    open(h, Start::Path(dual.clone()), 960.)?;
    let writer = h.win;
    h.act("readonly");
    h.act("history");
    h.key("right");
    h.act("history-dates");
    h.key("escape");
    h.key("enter");
    dialog(h, "history");
    h.key("escape");
    assert_eq!(h.source(), "磁盘");
    assert_eq!(mac::call("versions", json!({"path":dual})), rows);
    h.act("readonly");
    h.pass("readonly_history_navigation_cannot_restore_an_older_snapshot");
    h.key("cmd-down");
    h.text("与草稿");
    h.act("history");
    hover(h, 938., 610.);
    h.click(938., 610., false);
    h.key("up");
    hover(h, 730., 663.);
    hover(h, 160., 663.);
    h.click(160., 663., false);
    h.win = new_window(h, |h| {
        h.cx.update_window(h.win.into(), |_, w, cx| {
            let position = point(px(556.), px(664.));
            let modifiers = gpui::Modifiers {
                alt: true,
                ..Default::default()
            };
            w.dispatch_event(
                PlatformInput::MouseDown(MouseDownEvent {
                    position,
                    modifiers,
                    button: MouseButton::Left,
                    click_count: 1,
                    ..Default::default()
                }),
                cx,
            );
            w.dispatch_event(
                PlatformInput::MouseUp(MouseUpEvent {
                    position,
                    modifiers,
                    button: MouseButton::Left,
                    click_count: 1,
                }),
                cx,
            );
        })
        .unwrap();
        h.draw();
    });
    h.draw();
    assert_eq!(h.source(), expected);
    h.key("cmd-down");
    h.text("独立编辑");
    h.key("cmd-w");
    h.apply(|ed, w, cx| ed.command("secondary", w, cx));
    h.win = writer;
    assert_eq!(h.source(), "磁盘与草稿");
    assert_eq!(fs::read_to_string(&dual)?, "磁盘");
    h.pass("option_restore_opens_independent_copy_after_browsing_bom_versions");
    h.act("history");
    h.act("history-delete");
    fs::write(&dual, "其他程序更新")?;
    h.act("history-confirm-delete");
    assert_eq!(mac::call("versions", json!({"path":dual})), rows);
    h.key("cmd-w");
    assert_eq!(h.source(), "磁盘与草稿");
    assert_eq!(fs::read_to_string(&dual)?, "其他程序更新");
    h.key("cmd-z");
    h.pass("external_change_during_history_delete_preserves_all_versions");
    close(h, previous);

    open(h, Start::Path(dual.clone()), 960.)?;
    h.act("history");
    assert_eq!(
        mac::call(
            "remove-version",
            json!({
                "path": &dual, "versionPath": rows[1]["path"], "token": rows[1]["token"]
            })
        ),
        true
    );
    h.key("right");
    h.act("history-first");
    h.key("enter");
    dialog(h, "history");
    assert_eq!(h.source(), "其他程序更新");
    h.key("left");
    h.key("enter");
    assert_eq!(h.source(), expected);
    h.key("cmd-z");
    assert_eq!(h.source(), "其他程序更新");
    close(h, previous);
    h.pass("missing_browsed_snapshot_cannot_replace_text_and_newer_snapshot_still_restores");

    for width in [640, 960] {
        let damaged = root.join(format!("不可解码-{width}.md"));
        save_version(&damaged, [0, 0, 0])?;
        fs::write(&damaged, "文稿")?;
        open(h, Start::Path(damaged.clone()), width as f32)?;
        h.act("history");
        h.act("history-dates");
        h.key("escape");
        h.key("enter");
        dialog(h, "history");
        h.key("escape");
        assert_eq!(h.source(), "文稿");
        assert_eq!(fs::read_to_string(&damaged)?, "文稿");
        close(h, previous);
    }
    h.pass("unreadable_snapshot_cannot_be_restored_in_wide_or_narrow_window");

    let identical = root.join("相同.md");
    save_version(&identical, "相同内容")?;
    open(h, Start::Path(identical.clone()), 640.)?;
    h.act("history");
    h.act("history-dates");
    h.key("escape");
    h.key("enter");
    dialog(h, "history");
    h.key("cmd-w");
    h.text("继续");
    assert_eq!(h.source(), "继续相同内容");
    h.key("cmd-z");
    assert_eq!(h.source(), "相同内容");
    close(h, previous);
    h.pass("identical_version_cannot_replace_document_and_close_returns_to_writing");
    Ok(())
}
