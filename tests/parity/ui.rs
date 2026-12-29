//! Document-window controls in GPUI with a private clipboard.
use super::{Editor, Harness, Start, mac, size};
use gpui::{
    AppContext, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PinchEvent,
    PlatformInput, point, px,
};
use serde_json::json;
use std::time::{Duration, Instant};

#[path = "ui_articles.rs"]
mod articles;
#[path = "ui_editing.rs"]
mod editing;
#[path = "ui_menus.rs"]
mod menus;
#[path = "ui_pointer.rs"]
mod pointer;
#[path = "ui_tips.rs"]
mod tips;
#[path = "ui_widgets.rs"]
mod widgets;
#[path = "ui_windows.rs"]
mod windows;

pub(super) fn exercise(parent: &mut Harness, home: &std::path::Path) -> anyhow::Result<()> {
    articles::exercise(parent, home)?;
    windows::exercise(parent, home)?;
    let mut h = Harness::new();
    h.act("set:locale:English");
    h.act("set:statusbar:true");
    menus::exercise(&mut h)?;
    parent.checks.extend(h.checks);
    let mut h = Harness::new();
    h.act("set:locale:English");
    h.act("set:statusbar:true");
    editing::exercise(&mut h);
    inspector(&mut h);
    pointer::exercise(&mut h);
    widgets::exercise(&mut h)?;
    tips::exercise(&mut h)?;
    parent.checks.extend(h.checks);
    Ok(())
}

fn copied() -> String {
    mac::call("paste", json!({}))["text"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn tick(h: &mut Harness) {
    h.apply(|ed, w, cx| ed.tick(w, cx));
    h.draw();
}

fn inspector(h: &mut Harness) {
    const DRAFT: &str = "A🍃bc\n\n> quote\n\n1. ordered\n\n- bullet\n\n| Heading | Other |\n|---|---|\n| Body | Next |\n\n---\n\n```rust\nlet n = 7;\n```\n\n`inline` [jump](#top)";
    h.text(DRAFT);
    h.act("goto:5");
    h.key("cmd-alt-i");
    h.click(98., 531., false);
    mac::clipboard("before measuring", None);
    h.click(910., 531., false);
    assert_eq!(copied(), "before measuring");
    tick(h);
    h.act("files");
    std::thread::sleep(Duration::from_millis(320));
    tick(h);
    h.act("sidebar");
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        mac::call("pump", json!({"seconds":0.01}));
        tick(h);
        h.act("inspect-copy");
        if copied().starts_with("#write p {") {
            break;
        }
        assert!(Instant::now() < deadline, "{}", copied());
    }
    assert!(copied().contains("font-size:"));
    h.pass("inspector_waits_for_current_styles_across_sidebar_changes_without_copying_empty_text");

    for (word, selector) in [
        ("quote", "blockquote"),
        ("ordered", "ol"),
        ("bullet", "ul"),
        ("Heading", "th"),
        ("Body", "td"),
        ("---\n\n", "hr"),
        ("let n", "pre"),
        ("inline", "code"),
        ("jump", "a"),
    ] {
        h.act(&format!("goto:{}", DRAFT.find(word).unwrap() + 1));
        h.act("inspect-copy");
        let css = copied();
        assert!(
            css.starts_with(&format!("#write {selector} {{")),
            "{word}: {css}"
        );
    }
    h.key("cmd-/");
    h.act("inspect-copy");
    assert!(copied().starts_with("#write pre {"));
    h.key("cmd-/");
    h.pass("inspector_tracks_quote_lists_table_cells_rule_code_links_and_source_mode");

    h.click(44., 561., false);
    h.key("down");
    h.key("enter");
    h.act("inspect-copy");
    let pinned = copied();
    assert!(
        pinned.contains("font-size:") && !pinned.starts_with("#write a {"),
        "{pinned}"
    );
    h.act("goto:5");
    h.act("inspect-copy");
    assert_eq!(copied(), pinned);
    h.click(44., 561., false);
    h.key("up");
    h.key("enter");
    h.act("inspect-copy");
    assert!(copied().starts_with("#write p {"), "{}", copied());
    h.click(32., 531., false);
    h.click(910., 531., false);
    assert!(
        copied().contains("UTF-8 0..7  ·  UTF-16 +3"),
        "{}",
        copied()
    );
    h.click(850., 531., false);
    tick(h);
    h.click(942., 531., false);
    assert_eq!(h.source(), DRAFT);
    h.key("cmd-z");
    assert_eq!(h.source(), "");
    h.pass("inspector_sample_picker_pins_then_follows_caret_and_closing_during_reload_leaves_undo_intact");
}
