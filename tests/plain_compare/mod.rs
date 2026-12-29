use super::*;
use std::path::Path;

mod alignment;
mod anchor;
mod appearance;
mod autosave;
mod blocks;
mod cross_selection;
mod diagrams;
mod entry;
mod groups;
mod hidden;
mod hover;
mod images;
mod jump;
mod menu;
mod narrow;
mod network;
mod recovery;
mod selection;
mod selection_jump;
mod source;
mod source_jump;
mod stale;

fn open(h: &mut Harness, start: Start) -> anyhow::Result<()> {
    h.win = h.cx.open_window(size(px(960.), px(700.)), |w, cx| {
        cx.new(|ctx| Editor::new(start, w, ctx))
    })?;
    h.draw();
    Ok(())
}

fn resize(h: &mut Harness, width: f32) {
    h.cx.update_window(h.win.into(), |_, w, cx| {
        w.resize(size(px(width), px(700.)));
        w.bounds_changed(cx);
    })
    .unwrap();
    h.draw();
}

fn scroll(h: &mut Harness, x: f32, y: f32, pixels: f32) {
    h.cx.update_window(h.win.into(), |_, w, cx| {
        w.dispatch_event(
            PlatformInput::Scroll(gpui::ScrollEvent {
                position: point(px(x), px(y)),
                delta: gpui::ScrollDelta::Pixels(point(px(0.), px(-pixels))),
                ..Default::default()
            }),
            cx,
        );
    })
    .unwrap();
    h.draw();
}

pub(super) fn run(h: &mut Harness, home: &Path) -> anyhow::Result<()> {
    let original = h.win;
    recovery::run(h, home)?;
    entry::run(h, home)?;
    menu::run(h, home)?;
    appearance::run(h, home)?;
    alignment::run(h, home)?;
    groups::run(h)?;
    blocks::run(h)?;
    anchor::run(h)?;
    narrow::run(h)?;
    hover::run(h)?;
    images::run(h, home)?;
    diagrams::run(h)?;
    source::run(h, home)?;
    selection::run(h, home)?;
    cross_selection::run(h, home)?;
    autosave::run(h, home)?;
    stale::run(h, home)?;
    source_jump::run(h, home)?;
    selection_jump::run(h, home)?;
    jump::run(h, home)?;
    hidden::run(h, home)?;
    h.win = original;
    Ok(())
}

// This case shares the loopback server with the editor's remote image tests.
pub(super) fn remote_images(
    h: &mut Harness,
    home: &Path,
    base: &str,
    requests: &std::sync::atomic::AtomicUsize,
    release: &std::sync::mpsc::Sender<()>,
) -> anyhow::Result<()> {
    let original = h.win;
    network::run(h, home, base, requests, release)?;
    h.win = original;
    Ok(())
}
