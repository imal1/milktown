use super::{Feed, Harness, Path, await_dialog, fs, json, update, wait_for};
use crate::{Editor, Start};
use gpui::{AppContext, WindowHandle, px, size};

// Each window gets a real, signed copy of /usr/bin/true inside a test bundle.
fn ready(h: &mut Harness, feed: &Feed, archive: &[u8]) -> anyhow::Result<WindowHandle<Editor>> {
    h.win = h.cx.open_window(size(px(960.), px(700.)), |w, cx| {
        cx.new(|ctx| Editor::new(Start::Blank, w, ctx))
    })?;
    h.draw();
    h.act("set:locale:简体中文");
    let mut release = feed.release();
    release["assets"][0]["digest"] = json!(format!("sha256:{}", update::sha256_bytes(archive)));
    h.act("check-update");
    feed.serve("/latest", release.to_string().as_bytes())?;
    await_dialog(h, "update-available", "发现新版本 v9.9.9");
    h.key("enter");
    feed.serve("/archive", archive)?;
    wait_for(h, "verification", |h| {
        h.apply(|ed, _, _| {
            ed.visible_notice() == Some("正在校验更新包…") || ed.active_dialog().is_some()
        })
    });
    if h.apply(|ed, _, _| ed.active_dialog().is_none()) {
        h.act("check-update");
        h.apply(|ed, _, _| assert_eq!(ed.visible_notice(), Some("正在校验更新包…")));
    }
    await_dialog(h, "update-ready", "更新已就绪（v9.9.9）");
    Ok(h.win)
}

pub(super) fn exercise(
    h: &mut Harness,
    feed: &Feed,
    archive: &[u8],
    staging: &Path,
    target: &Path,
) -> anyhow::Result<()> {
    let draft = h.win;
    h.act("set:autoSave:false");
    h.text("未保存的段落");
    h.key("cmd-a");
    assert!(h.apply(|ed, _, _| ed.doc.dirty()));

    ready(h, feed, archive)?;
    h.key("escape");
    let prepared = fs::read_dir(staging)?.next().unwrap()?.path();
    assert_eq!(fs::read(prepared.join(update::ASSET_NAME))?, archive);
    h.apply(|ed, w, cx| ed.command("close", w, cx));
    assert!(!h.cx.update(|cx| cx.windows().contains(&h.win.into())));
    assert!(!prepared.exists());
    h.pass("update_closing_after_dismissing_restart_discards_the_verified_package");

    let first = ready(h, feed, archive)?;
    let prior = fs::read_dir(staging)?.next().unwrap()?.path();
    let second = ready(h, feed, archive)?;
    h.win = first;
    h.key("enter");
    h.win = draft;
    h.apply(|ed, _, _| assert_eq!(ed.active_dialog().unwrap().0, "pending"));
    assert!(prior.exists());
    h.win = second;
    h.key("enter");
    assert!(!prior.exists());
    assert!(fs::read_dir(staging)?.next().is_some());
    h.win = draft;
    h.key("escape");
    assert!(fs::read_dir(staging)?.next().is_none());
    assert_eq!(
        fs::read_to_string(target.join("original"))?,
        "prior version"
    );
    assert_eq!(h.selected(), "未保存的段落");
    h.text("保留");
    assert_eq!(h.source(), "保留");
    h.key("cmd-z");
    assert_eq!(h.source(), "未保存的段落");
    h.key("cmd-z");
    assert_eq!(h.source(), "");
    h.pass("update_canceling_restart_keeps_unsaved_windows_open_and_discards_all_staged_copies");
    Ok(())
}
