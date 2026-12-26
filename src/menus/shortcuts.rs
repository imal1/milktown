//! AppKit applies the user's per-application shortcuts to NSMenu. GPUI gets
//! the key event before AppKit does, so honor the replacement there as well.
use super::{Command, Entry, key_label};
use gpui::{App, InputPreference, KeybindingKeystroke, Keystroke, OperatingSystem};
use std::cell::RefCell;

struct Override {
    id: String,
    label: String,
    original: Option<KeybindingKeystroke>,
    replacement: KeybindingKeystroke,
}

thread_local! {
    static CUSTOM: RefCell<Vec<Override>> = const { RefCell::new(Vec::new()) };
}

fn binding(raw: &str, flags: u64) -> Option<String> {
    let c = raw.chars().next()?;
    let name = match c {
        '\r' | '\u{3}' => "enter".into(),
        '\t' | '\u{19}' => "tab".into(),
        '\u{8}' | '\u{7f}' => "backspace".into(),
        '\u{1b}' => "escape".into(),
        ' ' => "space".into(),
        '\u{f700}' => "up".into(),
        '\u{f701}' => "down".into(),
        '\u{f702}' => "left".into(),
        '\u{f703}' => "right".into(),
        '\u{f704}'..='\u{f726}' => format!("f{}", c as u32 - 0xf703),
        '\u{f728}' => "delete".into(),
        '\u{f729}' => "home".into(),
        '\u{f72b}' => "end".into(),
        '\u{f72c}' => "pageup".into(),
        '\u{f72d}' => "pagedown".into(),
        _ => raw.to_lowercase(),
    };
    let mut key = String::new();
    for (bit, prefix) in [(20, "cmd-"), (18, "ctrl-"), (19, "alt-"), (17, "shift-")] {
        if flags & (1 << bit) != 0 {
            key.push_str(prefix)
        }
    }
    // A malformed custom entry must never capture ordinary typed text.
    if key.is_empty() && !('\u{f700}'..='\u{f72d}').contains(&c) {
        return None;
    }
    key.push_str(&name);
    Some(key)
}

pub(super) fn refresh() {
    let raw = crate::mac::call("services-shortcuts", serde_json::json!({}));
    let mut changes = Vec::new();
    if let Some(entries) = raw.as_object() {
        for (id, v) in entries {
            let entry = super::lookup(id);
            if entry.is_none() && !id.starts_with("export-user") {
                continue;
            }
            let Some(key) = binding(
                v[0].as_str().unwrap_or_default(),
                v[1].as_u64().unwrap_or_default(),
            ) else {
                continue;
            };
            let Ok(stroke) = Keystroke::parse_with_os(&key, OperatingSystem::Mac) else {
                continue;
            };
            let original = Keystroke::parse(entry.map_or("", |e| e.key))
                .ok()
                .map(KeybindingKeystroke::from_keystroke);
            if original.as_ref().is_some_and(|k| stroke.should_match(k)) {
                continue;
            }
            changes.push(Override {
                id: id.clone(),
                label: key_label(&key),
                original,
                replacement: KeybindingKeystroke::from_keystroke(stroke),
            });
        }
    }
    CUSTOM.set(changes);
}

pub fn shortcut_label(entry: &Entry) -> String {
    CUSTOM.with_borrow(|bindings| {
        bindings
            .iter()
            .find(|b| b.id == entry.id)
            .map(|b| b.label.clone())
            .unwrap_or_else(|| key_label(entry.key))
    })
}

pub(super) fn listen(cx: &mut App) {
    cx.intercept_keystrokes(|event, w, cx| {
        if event.input_preference == InputPreference::CharacterInput {
            return;
        }
        let key = &event.keystroke;
        let target = CUSTOM.with_borrow(|bindings| {
            if let Some(b) = bindings.iter().find(|b| key.should_match(&b.replacement)) {
                return Some(b.id.clone());
            }
            bindings
                .iter()
                .any(|b| b.original.as_ref().is_some_and(|old| key.should_match(old)))
                .then(String::new)
        });
        if let Some(id) = target {
            if !id.is_empty() {
                w.dispatch_action(Box::new(Command(id)), cx);
            }
            cx.stop_propagation();
        }
    })
    .detach();
}
