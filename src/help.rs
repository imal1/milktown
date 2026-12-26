use crate::{menus, settings::Prefs};
pub fn article(id: &str, p: &Prefs) -> String {
    let mut out = String::new();
    match id {
        "shortcuts" => {
            out.push_str(p.tr("# Shortcut Keys\n\n", "# 快捷键\n\n"));
            for (en, zh, group) in menus::MAIN {
                let mut lines = String::new();
                shortcut_lines(group, p, &mut lines);
                if lines.is_empty() {
                    continue;
                }
                out.push_str(&format!("## {}\n\n", p.tr(en, zh)));
                out.push_str(&lines);
                out.push('\n')
            }
        }
        "licenses" => {
            out = crate::mac::call("notices", serde_json::json!({}))
                .as_str()
                .unwrap_or_default()
                .to_owned()
        }
        "reference" => {
            out = if p.zh() {
                include_str!("../assets/reference-zh.md")
            } else {
                include_str!("../assets/reference.md")
            }
            .to_owned()
        }
        _ => {
            out = if p.zh() {
                include_str!("../assets/guide-zh.md")
            } else {
                include_str!("../assets/guide.md")
            }
            .to_owned()
        }
    }
    out
}

fn shortcut_lines(entries: &[menus::Entry], p: &Prefs, out: &mut String) {
    for entry in entries {
        if let Some(children) = menus::submenu(entry.id) {
            shortcut_lines(children, p, out);
            continue;
        }
        let key = menus::shortcut_label(entry);
        if !key.is_empty() {
            out.push_str(&format!("- {}　`` {} ``\n", entry.title(p), key));
        }
    }
}
