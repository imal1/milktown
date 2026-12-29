use super::*;
use std::path::Path;

mod entry;

fn open(h: &mut Harness, start: Start) -> anyhow::Result<()> {
    h.win = h.cx.open_window(size(px(960.), px(700.)), |w, cx| {
        cx.new(|ctx| Editor::new(start, w, ctx))
    })?;
    h.draw();
    Ok(())
}

pub(super) fn run(h: &mut Harness, home: &Path) -> anyhow::Result<()> {
    let original = h.win;
    entry::run(h, home)?;
    h.win = original;
    Ok(())
}
