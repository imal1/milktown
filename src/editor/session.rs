//! Window state is separate from draft recovery. This file contains positions
//! and paths only. Drafts always take precedence over a previously open file.
use super::*;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
pub(super) struct SavedWindow {
    path: PathBuf,
    folder: Option<PathBuf>,
    frame: [f32; 4],
    group: u64,
    order: usize,
    active: bool,
    selection: [usize; 2],
    top: usize,
    offset: f32,
    source: bool,
    read_only: bool,
    zoom: f32,
    sidebar: Option<SideKind>,
}

impl SavedWindow {
    pub(super) fn bounds(&self, cx: &App) -> Option<Bounds<Pixels>> {
        let [x, y, w, h] = self.frame;
        if !(380. ..=32000.).contains(&w) || !(280. ..=16000.).contains(&h) {
            return None;
        }
        let origin = gpui::point(px(x), px(y));
        // A removed display must not strand a window outside the desktop.
        let title = origin + gpui::point(px(w / 2.), px(15.));
        cx.displays()
            .iter()
            .any(|d| d.bounds().contains(&title))
            .then(|| Bounds::new(origin, size(px(w), px(h))))
    }
    pub(super) fn apply(self, ed: &mut Editor) {
        if let Some(folder) = self.folder.filter(|p| p.is_dir()) {
            ed.file.folder = Some(folder)
        }
        if let Some(kind) = self.sidebar {
            ed.switch_side(kind)
        } else {
            ed.side.open = false
        }
        ed.doc.readonly |= self.read_only;
        ed.modes.source = self.source;
        ed.modes.zoom = self.zoom.clamp(0.5, 3.);
        ed.doc.select(Selection {
            anchor: self.selection[0],
            head: self.selection[1],
        });
        ed.selection_to_restore = Some((ed.doc.bound(self.top), self.offset.clamp(-4000., 4000.)));
        ed.need_caret = false;
        ed.layout_dirty = true;
    }
    fn capture(ed: &Editor, w: &Window, active: Option<gpui::WindowId>) -> Option<Self> {
        if ed.settings || ed.help_title.is_some() {
            return None;
        }
        let path = ed.file.path.as_ref().or(ed.file.folder.as_ref())?.clone();
        let window = w.window_handle().window_id();
        let tabs = w.tabbed_windows().unwrap_or_default();
        let group = tabs.first().map_or(window, |tab| tab.id).as_u64();
        let order = tabs.iter().position(|tab| tab.id == window).unwrap_or(0);
        let b = w.window_bounds().get_bounds();
        let top = ed.page.hit(0., ed.scroll + 5.);
        Some(Self {
            path,
            folder: ed.file.folder.clone(),
            frame: [
                b.origin.x.into(),
                b.origin.y.into(),
                b.size.width.into(),
                b.size.height.into(),
            ],
            group,
            order,
            active: active == Some(window),
            selection: [ed.doc.sel.anchor, ed.doc.sel.head],
            top,
            offset: ed.page.caret(top).y - ed.scroll,
            source: ed.modes.source,
            read_only: ed.doc.readonly,
            zoom: ed.modes.zoom,
            sidebar: ed.side.open.then_some(match ed.side.kind {
                SideKind::Search => SideKind::Files,
                k => k,
            }),
        })
    }
}

fn enabled(prefs: &Prefs) -> bool {
    prefs.on("recent")
        && (prefs.get("launch") == "Restore" || mac::call("resume-windows", json!({})) == true)
}

/// A Dock quit with no windows bypasses document termination callbacks.
/// Snapshot the remaining windows after an explicit close. During Quit the
/// complete pre-close session has already been recorded and must be kept.
pub fn track_closed_windows(cx: &App) {
    cx.on_window_closed(|cx, _| {
        if !cx.global::<Runtime>().quitting {
            cx.defer(|cx| {
                let runtime = cx.global::<Runtime>();
                if runtime.quitting {
                    return;
                }
                if !runtime.test && cx.windows().is_empty() {
                    if runtime.prefs.on("quitLast")
                        && runtime.opening.is_empty()
                        && !runtime.opening_settings
                    {
                        // The normal quit path records the session and completes
                        // the application's pending termination delegate callback.
                        request_quit(cx);
                        return;
                    }
                    menus::idle(cx, &runtime.prefs);
                }
                if let Err(e) = save_session(cx) {
                    eprintln!("Could not update window list: {e}");
                }
            });
        }
    })
    .detach();
}

pub fn save_session(cx: &mut App) -> std::io::Result<()> {
    let path = storage::root().join("Session.json");
    if !enabled(&cx.global::<Runtime>().prefs) {
        if path.is_file() {
            std::fs::remove_file(path)?
        }
        return Ok(());
    }
    let active = cx.active_window().map(|h| h.window_id());
    let mut entries = Vec::new();
    for handle in cx.windows() {
        if let Some(h) = handle.downcast::<Editor>()
            && let Ok(Some(entry)) = h.update(cx, |ed, w, _| SavedWindow::capture(ed, w, active))
        {
            entries.push(entry);
        }
    }
    entries.sort_by_key(|entry| (entry.group, entry.order));
    storage::write_json(&path, &entries)
}

pub fn restore_session(cx: &mut App, mut opened: HashSet<PathBuf>) -> bool {
    if !enabled(&cx.global::<Runtime>().prefs) {
        return false;
    }
    let mut rows: Vec<SavedWindow> =
        storage::read_json(&storage::root().join("Session.json")).unwrap_or_default();
    rows.retain(|s| {
        s.path.is_absolute()
            && (s.path.is_file() || s.path.is_dir())
            && opened.insert(storage::canonical(&s.path))
    });
    if rows.is_empty() {
        return false;
    }
    cx.spawn(async move |app| {
        let mut active = None;
        let mut current = None;
        let mut parent = 0;
        for entry in rows {
            if current != Some(entry.group) {
                current = Some(entry.group);
                parent = 0;
            }
            let selected = entry.active;
            let start = Start::Path(entry.path.clone());
            let Some(task) = app.update(|cx| window_task(cx, start, parent, Some(entry))) else {
                continue;
            };
            if let Ok(handle) = task.await {
                if parent == 0 {
                    parent = handle
                        .update(app, |_, w, _| {
                            mac::invoke(Some(w), "window", json!({}))
                                .as_i64()
                                .unwrap_or_default()
                        })
                        .unwrap_or_default();
                }
                if selected {
                    active = Some(handle)
                }
            }
        }
        if let Some(handle) = active {
            let _ = handle.update(app, |_, w, _| w.activate_window());
        }
    })
    .detach();
    true
}

pub fn initial_path(prefs: &Prefs) -> Option<PathBuf> {
    if prefs.get("launch") == "Custom" {
        let folder = prefs.get("launchFolder").trim();
        let p = if let Some(s) = folder.strip_prefix("~/") {
            PathBuf::from(std::env::var_os("HOME")?).join(s)
        } else {
            PathBuf::from(folder)
        };
        return (p.is_absolute() && p.is_dir()).then_some(p);
    }
    if !prefs.on("recent") {
        return None;
    }
    match prefs.get("launch") {
        "Recent" => storage::recent().into_iter().find(|p| p.is_file()),
        "Folder" => storage::recent().into_iter().find_map(|p| {
            if p.is_dir() {
                Some(p)
            } else {
                p.parent().filter(|p| p.is_dir()).map(Path::to_path_buf)
            }
        }),
        _ => None,
    }
}
