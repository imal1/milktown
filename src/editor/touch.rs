//! The system Touch Bar is a second command surface. It has no text store or
//! editing state of its own. Actions use the same IDs and checks as the menu.
use super::*;
use serde_json::{Value, json};
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct State {
    block: &'static str,
    zh: bool,
    source: bool,
    readonly: bool,
    selected: bool,
    checked: u8,
}

const INLINE: [&str; 4] = ["bold", "italic", "link", "image"];
const LIST: [&str; 5] = ["bullet", "ordered", "task", "outdent", "indent"];
const STYLES: [&str; 11] = [
    "paragraph",
    "quote",
    "table",
    "code-block",
    "math-block",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
];
const EXTRAS: [&str; 4] = ["sidebar", "source", "new-tab", "emoji"];

impl Editor {
    fn touch_block(&self) -> &'static str {
        if self.field.is_some() || self.overlay.dialog.is_some() || self.plain_compare.is_some() {
            return "";
        }
        let row = &self.doc.index.lines[self.doc.line(self.doc.cursor())];
        match &row.kind {
            Kind::Heading(n) => {
                ["paragraph", "h1", "h2", "h3", "h4", "h5", "h6"][usize::from(*n).min(6)]
            }
            Kind::Quote | Kind::Alert(_) => "quote",
            Kind::Item if ListStyle::Task.matches(row) => "task",
            Kind::Item if ListStyle::Ordered.matches(row) => "ordered",
            Kind::Item => "bullet",
            k if k.table() => "table",
            k if k.code() => "code-block",
            Kind::MathStart | Kind::Math | Kind::MathEnd | Kind::MathSingle => "math-block",
            _ => "paragraph",
        }
    }
    pub(super) fn sync_touch_bar(&mut self, w: &Window) {
        let block = self.touch_block();
        let checked = ["bold", "italic", "sidebar"]
            .into_iter()
            .enumerate()
            .fold(0, |flags, (i, command)| {
                flags | (u8::from(self.is_checked(command)) << i)
            });
        let state = State {
            block,
            zh: self.prefs.zh(),
            source: self.modes.source,
            readonly: self.doc.readonly,
            checked,
            selected: !self.doc.sel.empty(),
        };
        if self.touch_state == Some(state) {
            return;
        }
        self.touch_state = Some(state);
        if block.is_empty() {
            mac::invoke(Some(w), "services-touch", json!({}));
            return;
        }
        let (name, buttons): (&str, &[&str]) = if state.readonly {
            ("reading", &["sidebar", "outline", "source", "copy", "find"])
        } else if state.source {
            (
                "source",
                &["source", "sidebar", "outdent", "indent", "find", "emoji"],
            )
        } else {
            match block {
                "table" => (
                    "table",
                    &[
                        "row-before",
                        "row-after",
                        "col-before",
                        "col-after",
                        "alignment",
                        "resize-table",
                        "copy-table",
                    ],
                ),
                "code-block" => (
                    "code",
                    &["language", "outdent", "indent", "indent-code", "code-copy"],
                ),
                "math-block" => ("math", &["copy-tex", "copy-mathml", "math-image", "emoji"]),
                "bullet" | "ordered" | "task" => {
                    ("list", &["blocks", "inline", "lists", "outdent", "indent"])
                }
                _ => ("text", &["blocks", "space", "inline", "lists"]),
            }
        };
        let title = |id: &str| {
            menus::lookup(id).map_or(id.to_owned(), |entry| {
                entry.title(&self.prefs).trim_end_matches('…').to_string()
            })
        };
        let mut items = json!({
            "blocks":{"title":title(block),"label":self.tr("Block Styles","段落样式"),"popover":STYLES},
            "inline":{"label":self.tr("Inline Styles","行内样式"),"group":INLINE},
            "lists":{"icon":"list.bullet","label":self.tr("List Styles","列表样式"),"popover":LIST},
            "alignment":{"icon":"text.alignleft","label":self.tr("Alignment","对齐方式"),"popover":["align-left","align-center","align-right"]},
        });
        for id in buttons
            .iter()
            .copied()
            .chain(STYLES)
            .chain(LIST)
            .chain(INLINE)
            .chain(EXTRAS)
            .chain(["align-left", "align-center", "align-right"])
        {
            if items.get(id).is_some() || id == "space" {
                continue;
            }
            if let Some(entry) = menus::lookup(id) {
                let mut button = json!({"title":title(id),"icon":entry.icon,"checked":self.is_checked(id),"enabled":!self.disabled(id)});
                if id.len() == 2 && id.starts_with('h') {
                    button["title"] = Value::String(id.to_uppercase());
                }
                items[id] = button;
            }
        }
        mac::invoke(
            Some(w),
            "services-touch",
            json!({"layout":name,"buttons":buttons,"items":items,"optional":EXTRAS}),
        );
    }
}
