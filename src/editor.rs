use crate::{
    document::{Document, ListStyle, Selection},
    layout::{Modes, Page, PaintOptions, Typesetter},
    mac,
    markdown::{self, Kind},
    media::Media,
    menus::{self, Command},
    paint::{Brush, Rect},
    settings::{CATEGORIES, Prefs, SETTINGS},
    storage::{self, FileState, Recovery},
    table::{Align, Table, TableOp},
    theme::{Theme, mix},
};
use gpui::{
    App, Bounds, Context, CursorStyle, ElementInputHandler, EntityInputHandler, ExternalPaths,
    FocusHandle, Focusable, Global, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    PinchEvent, Pixels, Point, ScrollEvent, TitlebarOptions, UTF16Selection, Window,
    WindowAppearance, WindowBounds, WindowOptions, canvas, div, prelude::*, px, size,
};
use serde_json::{Value, json};
use std::{
    collections::{HashSet, VecDeque},
    ops::Range,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
mod articles;
mod blocks;
mod chrome;
mod commands;
mod editor_settings;
mod export_settings;
mod file_drag;
mod files;
mod formatting;
mod general_settings;
mod image_settings;
mod input;
mod inspector;
mod locations;
mod lookup;
mod markdown_settings;
mod plain_compare;
pub use plain_compare::PlainPane;
mod playback;
mod relocation;
mod results;
mod session;
pub use session::{initial_path, restore_session, save_session, track_closed_windows};
mod sidebar;
mod spelling;
mod syntax_change;
mod touch;
mod transfer;
mod updates;
mod versions;
mod widgets;

pub struct Runtime {
    pub prefs: Prefs,
    pub generation: u64,
    pub closed: Vec<PathBuf>,
    last_file_change: Option<relocation::FileUndo>,
    pub test: bool,
    pub quitting: bool,
    quit_decisions: HashSet<(gpui::WindowId, u64)>,
    opening: HashSet<PathBuf>,
    opening_settings: bool,
    update_checked: bool,
    pending_update: Option<crate::update::PreparedUpdate>,
}
impl Global for Runtime {}
impl Runtime {
    pub fn new(prefs: Prefs, test: bool) -> Self {
        Self {
            prefs,
            test,
            generation: 0,
            closed: Vec::new(),
            last_file_change: None,
            quitting: false,
            quit_decisions: HashSet::new(),
            opening: HashSet::new(),
            opening_settings: false,
            update_checked: false,
            pending_update: None,
        }
    }
}
pub enum Start {
    Blank,
    Path(PathBuf),
    Settings,
    SettingsAt(usize),
    Guide(String),
    Recovered(PathBuf, Recovery),
    Text(String),
    Action(String),
}
impl Start {
    pub fn external(path: PathBuf) -> Self {
        let extension = path
            .extension()
            .and_then(|ext| ext.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if path.is_file()
            && matches!(
                extension.as_str(),
                "docx"
                    | "odt"
                    | "rtf"
                    | "epub"
                    | "html"
                    | "htm"
                    | "rst"
                    | "tex"
                    | "org"
                    | "textile"
                    | "mediawiki"
            )
        {
            Start::Action(format!("import:{}", path.display()))
        } else {
            Start::Path(path)
        }
    }
}
#[derive(Default)]
struct Field {
    doc: Option<Document>,
    rect: Rect,
    page: Page,
    offset: f32,
}
impl Field {
    fn new(s: &str) -> Self {
        Self {
            doc: Some(Document::new(s)),
            ..Default::default()
        }
    }
    fn value(&self) -> String {
        self.doc.as_ref().map_or_else(String::new, Document::source)
    }
}
const FIND: usize = 0;
const REPLACE: usize = 1;
const SIDE: usize = 2;
const FILTER: usize = 3;
const FIRST: usize = 4;
const SECOND: usize = 5;
const QUICK: usize = 6;
const LANGUAGE: usize = 7;
#[derive(Default)]
struct Search {
    visible: bool,
    replace: bool,
    case: bool,
    regex: bool,
    words: bool,
    matches: Vec<Range<usize>>,
    replacements: Vec<String>,
    literal: String,
    error: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
enum SideKind {
    #[default]
    Outline,
    Articles,
    Files,
    Search,
}
#[derive(Clone)]
struct SideEntry {
    path: Option<PathBuf>,
    text: String,
    detail: String,
    mark: Option<results::TextHit>,
    depth: usize,
    dir: bool,
    offset: usize,
    expandable: bool,
}
#[derive(Clone, Copy, Default)]
struct FolderOptions {
    case: bool,
    words: bool,
    regex: bool,
    invalid: bool,
}
#[derive(Default)]
struct SideResults {
    items: Vec<SideEntry>,
    incomplete: bool,
}
struct Sidebar {
    pending_keys: Vec<String>,
    incomplete: bool,
    options: FolderOptions,
    grouped: results::Groups,
    previews: articles::Previews,
    previous_kind: SideKind,
    open: bool,
    kind: SideKind,
    width: f32,
    wanted_width: f32,
    scroll: f32,
    max_scroll: f32,
    items: Vec<SideEntry>,
    reveal: bool,
    expanded: HashSet<PathBuf>,
    folded: HashSet<usize>,
    search: bool,
    index: Option<usize>,
    keyboard: bool,
    cancel: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    refresh: bool,
    area: Rect,
    request: u64,
    results: Option<std::sync::mpsc::Receiver<(u64, SideResults)>>,
}
impl Sidebar {
    fn row_height(&self) -> f32 {
        match self.kind {
            SideKind::Articles => 88.,
            SideKind::Search => 20.,
            SideKind::Outline => 28.8,
            SideKind::Files => 30.,
        }
    }
}
impl Default for Sidebar {
    fn default() -> Self {
        Self {
            open: false,
            kind: SideKind::Outline,
            options: FolderOptions::default(),
            grouped: Default::default(),
            previews: Default::default(),
            previous_kind: SideKind::Files,
            width: 270.,
            wanted_width: 270.,
            scroll: 0.,
            max_scroll: 0.,
            items: Vec::new(),
            reveal: false,
            expanded: HashSet::new(),
            folded: HashSet::new(),
            search: false,
            index: None,
            keyboard: false,
            cancel: None,
            refresh: true,
            area: Rect::default(),
            request: 0,
            results: None,
            pending_keys: Vec::new(),
            incomplete: false,
        }
    }
}
#[derive(Clone)]
struct Choice {
    id: String,
    label: String,
    icon: String,
    key: String,
    enabled: bool,
    checked: bool,
}
impl Choice {
    fn new(id: &str, s: &str, icon: &str) -> Self {
        Self {
            id: id.into(),
            label: s.into(),
            icon: icon.into(),
            key: String::new(),
            enabled: true,
            checked: false,
        }
    }
    fn separator() -> Self {
        Self::new("-", "", "")
    }
}
struct Popup {
    parent: Option<Box<Popup>>,
    open_after: Option<Instant>,
    locations: bool,
    context: bool,
    keyboard: bool,
    items: Vec<Choice>,
    pos: (f32, f32),
    rect: Rect,
    hot: usize,
    scroll: f32,
}
impl Popup {
    fn row_height(&self, item: &Choice) -> f32 {
        match (self.context, item.id == "-") {
            (true, true) => 11.,
            (true, false) => 24.,
            (false, true) => 10.,
            (false, false) => 26.,
        }
    }
    fn height(&self) -> f32 {
        if self.locations {
            207. + self.items.len().saturating_sub(10) as f32 * 24.
        } else {
            self.items.iter().map(|it| self.row_height(it)).sum::<f32>() + 10.
        }
    }
    fn item_offset(&self, index: usize) -> f32 {
        if self.locations {
            match index {
                0..5 => 29. + index as f32 * 24.,
                5..10 => 150.,
                _ => 206. + (index - 10) as f32 * 24.,
            }
        } else {
            self.items[..index]
                .iter()
                .map(|c| self.row_height(c))
                .sum::<f32>()
        }
    }
}
struct Dialog {
    diagram_options: Option<Box<Prefs>>,
    history: Option<Box<versions::Browser>>,
    retry: Option<files::RetryOpen>,
    id: String,
    title: String,
    body: String,
    labels: Vec<String>,
    accept: String,
    secondary: String,
}
#[derive(Default)]
struct ModalState {
    dialog: Option<Dialog>,
    relocation: Option<relocation::DocMove>,
    link_target: Option<PathBuf>,
    image_request: Option<transfer::ImageRequest>,
    quick: bool,
    candidates: Vec<PathBuf>,
    quick_index: usize,
    quick_highlight: bool,
    quick_recent: usize,
    recent_count: usize,
    popup: Option<Popup>,
    math_override: Option<(usize, bool)>,
    stats: bool,
    stats_bottom: bool,
    box_rect: Rect,
}
#[derive(Clone)]
struct Hit {
    r: Rect,
    id: String,
}
#[derive(Clone)]
enum Pending {
    Share,
    Close,
    Quit,
    Open(PathBuf),
    Reload,
    Encoding(String),
}
struct Job {
    id: u64,
    action: String,
    rev: u64,
    selection: Selection,
}
#[derive(Default)]
struct Statistics {
    total: crate::document::Counts,
    read: usize,
    selection: Option<crate::document::Counts>,
    counter: crate::document::WordCounter,
}
enum Destination {
    Offset(usize),
    Anchor(String),
}
pub struct Editor {
    pub doc: Document,
    pub file: FileState,
    detached: Option<(PathBuf, Option<storage::Stamp>, u64, bool)>,
    pub prefs: Prefs,
    pub theme: Theme,
    pub modes: Modes,
    pub page: Page,
    plain_compare: Option<Box<plain_compare::Comparison>>,
    focus: FocusHandle,
    view: Rect,
    screen: Rect,
    scroll: f32,
    scroll_x: f32,
    preferred: Option<f32>,
    side: Sidebar,
    search: Search,
    pending_syntax: syntax_change::PendingSyntax,
    overlay: ModalState,
    fields: [Field; 8],
    language_suggestions: Vec<String>,
    language_index: Option<usize>,
    automatic_language: Option<(u64, usize)>,
    field: Option<usize>,
    hits: Vec<Hit>,
    service_state: Option<(u64, Selection, bool)>,
    service_generation: u64,
    touch_state: Option<touch::State>,
    touch_visible: bool,
    player: Option<crate::player::Player>,
    media: Media,
    image_batch: Option<transfer::ImageBatch>,
    spelling: spelling::Spelling,
    mouse: (f32, f32),
    drag: Option<String>,
    drag_origin: (f32, f32),
    pressed: bool,
    drag_selection: Selection,
    scroll_drag: f32,
    layout_dirty: bool,
    need_caret: bool,
    blink: bool,
    blink_at: Instant,
    system_dark: bool,
    help_title: Option<String>,
    last_title: String,
    menu_state: u64,
    notice: Option<(String, Instant)>,
    last_check: Instant,
    last_sidebar_check: Instant,
    jump_after: Option<(PathBuf, Destination)>,
    pending: Option<Pending>,
    jobs: Vec<Job>,
    tasks: VecDeque<String>,
    selection_to_restore: Option<(usize, f32)>,
    settings: bool,
    category: usize,
    settings_scroll: f32,
    settings_max: f32,
    export_pane: export_settings::ExportPane,
    last_scroll: Option<Instant>,
    generation: u64,
    ready: bool,
    last_export: Option<(String, Option<PathBuf>)>,
    stats: Statistics,
    stats_version: (u64, usize, usize),
    context_path: Option<PathBuf>,
    hover: String,
    mouse_at: Instant,
    tooltip: Option<String>,
    tip_pending: bool,
    quick_catalog: Vec<sidebar::Candidate>,
    quick_cancel: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    test: bool,
    inspector: inspector::Inspector,
    css_job: Option<u64>,
    css_width: f32,
    css_at: Instant,
    updates: updates::UpdateFlow,
}
fn is_dark(w: &Window) -> bool {
    matches!(
        w.appearance(),
        WindowAppearance::Dark | WindowAppearance::VibrantDark
    )
}
pub fn request_quit(cx: &mut App) {
    if cx.global::<Runtime>().quitting {
        return;
    }
    cx.global_mut::<Runtime>().quit_decisions.clear();
    cx.global_mut::<Runtime>().quitting = true;
    cx.defer(files::quit_next);
}
pub fn launch(cx: &mut App, start: Start, tab: i64) {
    if let Some(open) = window_task(cx, start, tab, None) {
        open.detach_and_log_err(cx)
    }
}
fn window_task(
    cx: &mut App,
    start: Start,
    tab: i64,
    saved: Option<session::SavedWindow>,
) -> Option<gpui::Task<anyhow::Result<gpui::WindowHandle<Editor>>>> {
    let prefs = matches!(start, Start::Settings | Start::SettingsAt(_));
    let target = if let Start::Path(p) = &start {
        Some(storage::canonical(p))
    } else {
        None
    };
    let mut existing = None;
    for handle in cx.windows() {
        if let Some(h) = handle.downcast::<Editor>()
            && let Ok(ed) = h.read(cx)
            && (prefs && ed.settings || target.is_some() && ed.file.path == target)
        {
            existing = Some(h);
            break;
        }
    }
    if let Some(handle) = existing {
        let _ = handle.update(cx, |ed, w, cx| {
            if let Start::SettingsAt(n) = start {
                ed.command(&format!("category:{n}"), w, cx)
            }
            w.activate_window()
        });
        return None;
    }
    // Native open events can arrive in batches before GPUI constructs a window.
    let runtime = cx.global_mut::<Runtime>();
    if prefs && std::mem::replace(&mut runtime.opening_settings, true) {
        return None;
    }
    if let Some(p) = &target
        && !runtime.opening.insert(p.clone())
    {
        return None;
    }
    let dim = if prefs {
        size(px(720.), px(480.))
    } else {
        size(px(1000.), px(780.))
    };
    let mut bounds = Bounds::centered(None, dim, cx);
    if !prefs && tab == 0 {
        let delta = (cx.windows().len() % 6) as f32 * 18.;
        bounds.origin += gpui::point(px(delta), px(delta));
    }
    if let Some(frame) = saved.as_ref().and_then(|s| s.bounds(cx)) {
        bounds = frame
    }
    let opts = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            title: Some("Milktown".into()),
            appears_transparent: true,
            traffic_light_position: Some(gpui::point(px(13.), px(13.))),
        }),
        window_min_size: Some(if prefs {
            size(px(650.), px(452.))
        } else {
            size(px(380.), px(280.))
        }),
        tabbing_identifier: (!prefs).then(|| "io.milktown.document".into()),
        is_minimizable: !prefs,
        app_id: Some("io.milktown.editor".into()),
        ..Default::default()
    };
    let open = cx.open_window(opts, move |w, cx| {
        let editor = cx.new(|cx| {
            let mut editor = Editor::new(start, w, cx);
            if let Some(saved) = saved {
                saved.apply(&mut editor);
                editor.sync_window(w, cx)
            }
            editor
        });
        if tab != 0 {
            mac::invoke(Some(w), "tab", json!({"parent":tab}));
        }
        editor
    });
    Some(cx.spawn(async move |app| {
        let result = open.await;
        app.update(|cx| {
            let runtime = cx.global_mut::<Runtime>();
            if prefs {
                runtime.opening_settings = false
            }
            if let Some(target) = target {
                runtime.opening.remove(&target);
            }
        });
        result
    }))
}
impl Editor {
    pub fn new(start: Start, w: &mut Window, cx: &mut Context<Self>) -> Self {
        crate::theme::install_fonts(cx);
        let runtime = cx.global::<Runtime>();
        let prefs = runtime.prefs.clone();
        let generation = runtime.generation;
        let test = runtime.test;
        let dark = is_dark(w);
        let theme = Theme::from_prefs(&prefs, dark);
        theme.register_faces(cx);
        let settings = matches!(start, Start::Settings | Start::SettingsAt(_));
        let category = if let Start::SettingsAt(n) = start {
            n
        } else {
            0
        };
        let help_title = if let Start::Guide(article) = &start {
            article
                .lines()
                .next()
                .and_then(|s| s.strip_prefix("# "))
                .map(String::from)
        } else {
            None
        };
        let mut file = FileState::new();
        let mut extra = None;
        let mut failed = None;
        let mut doc = match start {
            Start::Path(p) if p.is_dir() => {
                file.folder = Some(storage::canonical(&p));
                Document::new("")
            }
            Start::Path(p) => match file.load(&p) {
                Ok(doc) => doc,
                Err(err) => {
                    failed = Some((p, err));
                    Document::new("")
                }
            },
            Start::Guide(text) => {
                let mut d = Document::new(&text);
                d.readonly = true;
                d
            }
            Start::Text(text) => {
                let mut d = Document::new(&text);
                d.unsaved();
                d
            }
            Start::Recovered(p, r) => {
                let (state, d) = FileState::restore(p, r);
                file = state;
                extra = Some("recovered".into());
                d
            }
            Start::Action(s) => {
                extra = Some(s);
                Document::new("")
            }
            _ => Document::new(""),
        };
        doc.apply_markdown(&prefs);
        if doc.sel.empty() {
            doc.to(doc.content_position(doc.cursor()), false)
        }
        if file.path.is_none() && doc.is_empty() && prefs.get("eol") == "CRLF" {
            doc.eol = "\r\n"
        }
        if let Some(p) = file.path.as_ref().or(file.folder.as_ref())
            && !test
        {
            storage::remember(p, prefs.on("recent"));
            if prefs.on("recent") {
                mac::call("recent", json!({"path":p}));
            }
        }
        let folder = file.folder.is_some() && file.path.is_none();
        let handle = cx.focus_handle();
        w.focus(&handle, cx);
        let now = Instant::now();
        let modes = Modes {
            source: false,
            focus: prefs.on("focus"),
            writer: prefs.on("typewriter"),
            zoom: prefs.number("zoom") as f32 / 100.,
            field: false,
        };
        let mut editor = Self {
            help_title,
            service_state: None,
            service_generation: 0,
            touch_state: None,
            touch_visible: false,
            doc,
            file,
            detached: None,
            prefs: prefs.clone(),
            theme,
            modes,
            page: Page::default(),
            plain_compare: None,
            focus: handle,
            view: Rect::default(),
            screen: Rect::default(),
            scroll: 0.,
            scroll_x: 0.,
            preferred: None,
            side: Sidebar {
                open: folder || prefs.on("sidebar"),
                wanted_width: match prefs.number("sideWidth") {
                    0 => 270.,
                    px => px.clamp(146, 2400) as f32,
                },
                kind: if folder {
                    SideKind::Files
                } else {
                    SideKind::Outline
                },
                ..Sidebar::default()
            },
            search: Search::default(),
            pending_syntax: Default::default(),
            overlay: ModalState::default(),
            fields: std::array::from_fn(|_| Field::new("")),
            language_suggestions: vec![],
            language_index: None,
            automatic_language: None,
            field: None,
            hits: vec![],
            player: None,
            media: Media::default(),
            image_batch: None,
            spelling: spelling::Spelling::default(),
            mouse: (-1., -1.),
            drag: None,
            drag_origin: (0., 0.),
            pressed: false,
            drag_selection: Selection::default(),
            scroll_drag: 0.,
            layout_dirty: true,
            need_caret: false,
            blink: true,
            blink_at: now,
            system_dark: dark,
            last_title: String::new(),
            menu_state: 0,
            notice: None,
            last_check: now,
            last_sidebar_check: now,
            jump_after: None,
            pending: None,
            jobs: Vec::new(),
            tasks: VecDeque::new(),
            selection_to_restore: None,
            settings,
            category,
            settings_scroll: 0.,
            settings_max: 0.,
            export_pane: export_settings::ExportPane::default(),
            last_scroll: None,
            generation,
            ready: false,
            last_export: None,
            stats: Statistics::default(),
            stats_version: (u64::MAX, 0, 0),
            context_path: None,
            hover: String::new(),
            mouse_at: now,
            tooltip: None,
            tip_pending: false,
            quick_catalog: vec![],
            quick_cancel: None,
            test,
            inspector: Default::default(),
            css_job: None,
            css_width: 0.,
            css_at: now,
            updates: Default::default(),
        };
        if !test
            && !settings
            && editor.prefs.on("autoUpdate")
            && !cx.global::<Runtime>().update_checked
        {
            cx.global_mut::<Runtime>().update_checked = true;
            editor.updates.schedule_auto();
        }
        if editor.file.encoding != "UTF-8" {
            editor.notify(format!("{} · {}", editor.title(), editor.file.encoding))
        }
        if let Some((path, error)) = failed {
            editor.open_failed(&path, false, None, &error);
        }
        if let Some(action) = extra {
            editor.tasks.push_back(action)
        }
        if !test {
            let weak = cx.weak_entity();
            w.on_window_should_close(cx, move |window, app| {
                weak.update(app, |ui, cx| ui.request_close(window, cx))
                    .unwrap_or(true)
            });
            cx.observe_window_activation(w, |ui, w, cx| {
                if w.is_window_active() {
                    ui.menu_state = 0;
                    ui.side.refresh |= ui.side.kind == SideKind::Search;
                    ui.last_check = Instant::now() - Duration::from_secs(2)
                } else {
                    ui.overlay.popup = None;
                }
                cx.notify();
            })
            .detach();
            cx.observe_global_in::<Runtime>(w, |ui, w, cx| {
                if ui.generation != cx.global::<Runtime>().generation {
                    ui.receive_prefs(w, cx);
                    cx.notify()
                }
            })
            .detach();
            cx.observe_window_appearance(w, |ui, w, cx| {
                ui.refresh_theme(w, cx);
                cx.notify()
            })
            .detach();
            cx.on_app_quit(|ui, cx| {
                if ui.prefs.on("recovery") && !cx.global::<Runtime>().quitting {
                    let _ = ui.file.checkpoint(&ui.doc);
                }
                async {}
            })
            .detach();
            cx.spawn_in(w, async move |weak, app| {
                let mut interval = 50;
                loop {
                    app.background_executor()
                        .timer(Duration::from_millis(interval))
                        .await;
                    let Ok(next) = weak.update_in(app, |ui, w, cx| {
                        ui.tick(w, cx);
                        if ui.touch_visible
                            || ui.drag.is_some()
                            || ui.last_scroll.is_some()
                            || ui
                                .player
                                .as_ref()
                                .is_some_and(crate::player::Player::playing)
                        {
                            30
                        } else if !ui.jobs.is_empty()
                            || ui.css_job.is_some()
                            || ui.media.pending()
                            || ui
                                .overlay
                                .dialog
                                .as_ref()
                                .and_then(|d| d.history.as_ref())
                                .is_some_and(|v| v.pending())
                            || ui.image_batch.is_some()
                            || ui.overlay.popup.is_some()
                            || ui.side.results.is_some()
                        {
                            50
                        } else {
                            245
                        }
                    }) else {
                        break;
                    };
                    interval = next;
                }
            })
            .detach();
            if prefs.on("top") && !settings {
                mac::invoke(Some(w), "top", json!({"on":true}));
            }
        }
        editor.sync_window(w, cx);
        editor
    }
    fn tr<'a>(&self, en: &'a str, zh: &'a str) -> &'a str {
        self.prefs.tr(en, zh)
    }
    fn title(&self) -> String {
        if self.settings {
            return self.tr("Preferences", "偏好设置").into();
        }
        if let Some(title) = &self.help_title {
            return title.clone();
        }
        self.file
            .path
            .as_deref()
            .map(storage::name)
            .unwrap_or_else(|| self.tr("Untitled", "未命名").into())
    }
    fn sync_window(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let title = self.title();
        if self.last_title != title {
            w.set_window_title(&title);
            w.set_document_path(self.file.path.as_deref());
            self.last_title = title;
        }
        w.set_window_edited(self.doc.dirty());
        self.sync_services(w);
        if !self.test && (w.is_window_active() || !self.ready) {
            self.update_menus(cx)
        }
    }
    fn sync_services(&mut self, w: &Window) {
        if !self.test && !self.settings {
            let writing = self.field.is_none()
                && self.overlay.dialog.is_none()
                && self.plain_compare.is_none();
            let enabled = writing && !self.doc.readonly;
            let selection = if !writing {
                Selection::default()
            } else {
                self.doc.sel
            };
            let state = (self.doc.index.generation, selection, enabled);
            if self.service_state != Some(state) {
                self.service_state = Some(state);
                self.service_generation += 1;
                mac::invoke(
                    Some(w),
                    "services-select",
                    json!({"editable":enabled,"text":self.doc.slice(selection.range()),"generation":self.service_generation}),
                );
            }
            self.sync_touch_bar(w);
        }
    }
    fn refresh_theme(&mut self, w: &Window, cx: &mut Context<Self>) {
        if let Some(id) = self.css_job.take() {
            mac::forget(id)
        }
        self.css_width = 0.;
        self.system_dark = is_dark(w);
        self.theme = Theme::from_prefs(&self.prefs, self.system_dark);
        self.inspector.refresh(&self.theme.name);
        self.theme.register_faces(cx);
        self.media.clear();
        self.layout_dirty = true;
        self.menu_state = 0;
    }
    fn apply_prefs(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if !self.test {
            let committed = self.pending_syntax.merged(&self.prefs);
            if let Err(error) = committed.save() {
                self.notify(error.to_string())
            }
            let runtime = cx.global_mut::<Runtime>();
            runtime.generation += 1;
            runtime.prefs = committed;
            self.generation = runtime.generation;
            cx.refresh_windows();
        }
        self.stats_version.0 = u64::MAX;
        self.settings_scroll = self.settings_scroll.min(self.settings_max);
        self.refresh_theme(w, cx);
        self.side.refresh = true;
        self.need_caret = true;
    }
    fn measure_theme(&mut self, cx: &mut Context<Self>) {
        if (!self.inspector.visible && self.theme.custom_css.is_empty())
            || self.view.w < 1.
            || self.settings
        {
            return;
        }
        if self.css_width != self.view.w
            && (self.css_width == 0. || self.css_at.elapsed() > Duration::from_millis(300))
        {
            if let Some(id) = self.css_job.take() {
                mac::forget(id)
            }
            self.css_width = self.view.w;
            self.css_at = Instant::now();
            let mut request = self.theme.measure_request(&self.prefs, self.view.w);
            if !self.inspector.preview.is_empty() {
                request["css"] = format!(
                    "{}\n{}",
                    request["css"].as_str().unwrap_or_default(),
                    self.inspector.preview
                )
                .into();
            }
            self.css_job = Some(mac::start(None, "css", request));
        }
        if let Some(id) = self.css_job
            && let Some(data) = mac::take(id)
        {
            self.css_job = None;
            if self.css_width != self.view.w {
                return;
            }
            // Measuring a built-in theme to show CSS samples must not
            // replace the native layout just because the inspector is open.
            if self.inspector.visible {
                self.inspector.metrics = data.clone();
                cx.notify();
            }
            if !(self.theme.custom_css.is_empty() && self.inspector.preview.is_empty())
                && self.theme.measured(&data, &self.prefs)
            {
                self.side.refresh = true;
                self.media.clear();
                self.layout_dirty = true;
                self.need_caret = true;
            } else if let Some(error) = data["error"].as_str() {
                self.notify(error)
            }
            cx.notify()
        }
    }
    pub fn tick(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.drag_scroll(w, cx);
        self.check_spelling(false, w, cx);
        if let Some(start) = self.last_scroll {
            let elapsed = start.elapsed().as_millis();
            if elapsed >= 880 {
                self.last_scroll = None;
            }
            if elapsed >= 670 {
                cx.notify()
            }
        }
        if self
            .overlay
            .popup
            .as_ref()
            .and_then(|pop| pop.open_after)
            .is_some_and(|at| Instant::now() >= at)
        {
            self.open_submenu(false, w);
            cx.notify();
        }
        if self.tip_pending && self.mouse_at.elapsed().as_millis() > 520 {
            self.tip_pending = false;
            if let Some(text) = self.hover_text() {
                self.tooltip = Some(text);
                cx.notify()
            }
        }
        // AppKit may suspend draws while a document is occluded. Keep
        // its service requestor current even if no render callback arrived.
        self.sync_services(w);
        if self.service_state.is_some() {
            let reply = mac::invoke(Some(w), "services-reply", json!({}));
            self.touch_visible = reply["interactive"] == true;
            if let Some(command) = reply["touch"].as_str()
                && reply["generation"].as_u64() == Some(self.service_generation)
                && self.field.is_none()
                && self.overlay.dialog.is_none()
                && !self.disabled(command)
            {
                self.command(command, w, cx)
            }
            if let (Some(x), Some(y)) = (reply["point"][0].as_f64(), reply["point"][1].as_f64()) {
                self.lookup_at((x as f32, y as f32), w, cx)
            }
            let valid = reply["generation"].as_u64() == Some(self.service_generation)
                && self.service_state == Some((self.doc.index.generation, self.doc.sel, true))
                && self.field.is_none()
                && !self.input_blocked();
            if let Some(ext) = reply["attachment"].as_str() {
                self.camera_attachment(ext, valid, w, cx);
            } else if let Some(value) = reply["text"].as_str()
                && valid
            {
                self.doc.insert(value);
                self.changed(true, w, cx)
            }
        }
        self.measure_theme(cx);
        if let Some(p) = self.player.as_mut()
            && p.playing()
        {
            p.tick(w);
            cx.notify()
        }
        if self
            .overlay
            .dialog
            .as_mut()
            .and_then(|d| d.history.as_mut())
            .is_some_and(|browser| browser.tick(w))
        {
            cx.notify();
        }
        if self.plain_compare.as_mut().is_some_and(|view| view.tick(w)) {
            cx.notify();
        }
        if self.media.tick(w) {
            self.layout_dirty = true;
            cx.notify()
        }
        if let Some(task) = self.tasks.pop_front() {
            self.command(&task, w, cx)
        }
        self.poll_jobs(w, cx);
        self.poll_updates(w, cx);
        self.poll_image_batch(w, cx);
        if self.side.previews.poll() {
            cx.notify();
        }
        if let Some(receiver) = self.side.results.as_ref()
            && let Ok((id, items)) = receiver.try_recv()
        {
            self.side.results = None;
            if id == self.side.request && !self.side.refresh {
                self.accept_rows(items);
                let keys = std::mem::take(&mut self.side.pending_keys);
                for key in keys {
                    if !self.side.open || !self.navigate_side(&key, w, cx) {
                        break;
                    }
                }
                self.side.scroll = self.side.scroll.min(self.side.max_scroll);
                cx.notify()
            }
        }
        if self
            .notice
            .as_ref()
            .is_some_and(|(_, t)| t.elapsed().as_secs_f32() > 3.4)
        {
            self.notice = None;
            cx.notify()
        }
        if self.blink_at.elapsed().as_millis() > 465
            && w.is_window_active()
            && self.active().sel.empty()
        {
            self.blink = !self.blink;
            self.blink_at = Instant::now();
            cx.notify()
        }
        if self.last_check.elapsed().as_millis() > 700 {
            self.last_check = Instant::now();
            if self.theme.files_changed() {
                self.anchor_scroll();
                self.refresh_theme(w, cx);
                cx.notify()
            }
            if !self.settings {
                self.monitor_file(w, cx)
            }
        }
        if self.side.open
            && self.last_sidebar_check.elapsed().as_secs() > 3
            && matches!(self.side.kind, SideKind::Files | SideKind::Articles)
            && !self.side.search
            && self.side.results.is_none()
        {
            self.last_sidebar_check = Instant::now();
            self.side.refresh = true;
            cx.notify()
        }
    }
    fn active(&self) -> &Document {
        if let Some(i) = self.field {
            self.fields[i].doc.as_ref().unwrap()
        } else {
            &self.doc
        }
    }
    fn active_mut(&mut self) -> &mut Document {
        if let Some(i) = self.field {
            self.fields[i].doc.as_mut().unwrap()
        } else {
            &mut self.doc
        }
    }
    fn active_page(&self) -> (&Page, f32, f32) {
        if let Some(i) = self.field {
            let f = &self.fields[i];
            (
                &f.page,
                f.rect.x + if i == QUICK { 6. } else { 7. } - f.offset,
                f.rect.y + (f.rect.h - f.page.height) / 2.,
            )
        } else {
            (
                &self.page,
                self.view.x - self.scroll_x,
                self.view.y - self.scroll,
            )
        }
    }
    fn set_field(&mut self, i: usize, s: &str) {
        self.fields[i] = Field::new(s);
        self.fields[i].doc.as_mut().unwrap().to(s.len(), false)
    }
    fn select_field(&mut self, i: usize) {
        self.side.keyboard = false;
        self.side.pending_keys.clear();
        self.field = Some(i);
        let d = self.active_mut();
        d.select(0..d.len());
        self.blink = true
    }
    fn notify(&mut self, s: impl Into<String>) {
        self.notice = Some((s.into(), Instant::now()))
    }
    fn reset_blink(&mut self) {
        self.tip_pending = false;
        self.tooltip = None;
        self.blink = true;
        self.blink_at = Instant::now()
    }
    fn changed(&mut self, edited: bool, w: &mut Window, cx: &mut Context<Self>) {
        if self.automatic_language.is_some_and(|marker| {
            marker != (self.doc.index.generation, self.doc.cursor())
                || !self.doc.sel.empty()
                || self.field.is_some()
        }) {
            self.automatic_language = None;
        }
        self.reset_blink();
        if let Some(i) = self.field {
            if edited {
                self.field_changed(i)
            }
        } else {
            self.layout_dirty = true;
            self.need_caret = true;
            if edited {
                if !self.test {
                    w.set_window_edited(self.doc.dirty())
                }
                self.side.refresh |= matches!(self.side.kind, SideKind::Outline | SideKind::Search);
                if self.search.visible {
                    self.find_matches(false)
                }
                self.menu_state = 0;
            }
        }
        self.sync_services(w);
        if edited {
            w.notify_text_input_changed(&self.focus)
        } else {
            w.notify_text_selection_changed(&self.focus)
        }
        cx.notify()
    }
    fn scroll_max(&self) -> f32 {
        (self.page.height - self.view.h
            + if self.modes.writer {
                self.view.h * 0.48
            } else {
                0.
            })
        .max(0.)
    }
    fn clamp_scroll(&mut self) {
        let min = if self.modes.writer && self.prefs.on("centerCaret") {
            -self.view.h * 0.4
        } else {
            0.
        };
        self.scroll = self.scroll.clamp(min, self.scroll_max());
        self.scroll_x = self
            .scroll_x
            .clamp(0., (self.page.wide - self.view.w).max(0.));
    }
    fn ensure_page(&mut self, w: &Window) {
        if self.layout_dirty || self.page.width != self.view.w {
            self.doc.apply_markdown(&self.prefs);
            // Escape toggles just the formula under the caret. Keep the global
            // preference and the visibility of all other formulas unchanged.
            let local;
            let prefs = if let Some((at, visible)) = self.overlay.math_override
                && !self.modes.source
                && self.field.is_none()
                && self.doc.sel.empty()
                && !self.doc.readonly
                && self
                    .formula()
                    .is_some_and(|(outer, _, block)| !block && outer.start == at)
            {
                let mut copy = self.prefs.clone();
                copy.set("mathPreview", visible);
                local = copy;
                &local
            } else {
                self.overlay.math_override = None;
                &self.prefs
            };
            let mut engine = Typesetter {
                window: w,
                doc: &self.doc,
                theme: &self.theme,
                prefs,
                mode: self.modes,
                media: &mut self.media,
                path: self.file.path.as_deref(),
            };
            self.page = engine.reflow(self.view.w, std::mem::take(&mut self.page));
            self.layout_dirty = false;
        }
        // A return can reuse the whole page without a media pass.
        self.media.resuming_writer = false;
        if let Some((pos, dy)) = self.selection_to_restore.take() {
            self.scroll = self.page.caret(pos).y - dy;
        } else if self.need_caret {
            let r = self.page.caret(self.doc.cursor());
            let margin = if self.prefs.on("toolbar") { 68. } else { 16. };
            if self.modes.writer
                && (self.prefs.on("centerCaret") || r.y - self.scroll >= self.view.h * 0.5)
            {
                self.scroll = r.y - self.view.h * 0.44
            } else if r.y < self.scroll + 8. {
                self.scroll = r.y - 15.
            } else if r.bottom() > self.scroll + self.view.h - margin {
                self.scroll = r.bottom() - self.view.h + margin
            }
            if r.x < self.scroll_x {
                self.scroll_x = (r.x - 15.).max(0.)
            }
            if r.x > self.scroll_x + self.view.w - 8. {
                self.scroll_x = r.x - self.view.w + 18.
            }
        }
        self.need_caret = false;
        self.clamp_scroll();
    }
}
impl Focusable for Editor {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}
impl Render for Editor {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.receive_prefs(w, cx);
        self.sync_window(w, cx);
        self.ready = true;
        let this = cx.entity();
        let focus = self.focus.clone();
        let pointer = if self.drag.as_deref() == Some("drag-text") {
            CursorStyle::ClosedHand
        } else if self.drag.as_deref() == Some("divider") || self.hover == "divider" {
            CursorStyle::ResizeLeftRight
        } else if self.hover.starts_with("field:")
            || self.drag.as_deref() == Some("select")
            || self.hover.is_empty() && self.view.contains(self.mouse.0, self.mouse.1)
        {
            CursorStyle::IBeam
        } else if !self.hover.is_empty() && self.hover != "title" {
            CursorStyle::PointingHand
        } else {
            CursorStyle::Arrow
        };
        div()
            .size_full()
            .track_focus(&self.focus)
            .key_context("Milktown")
            .cursor(pointer)
            .on_action(
                cx.listener(|ui, action: &Command, w, cx| ui.command(&action.target(), w, cx)),
            )
            .on_modifiers_changed(cx.listener(|ui, _, _, cx| {
                if ui
                    .overlay
                    .dialog
                    .as_ref()
                    .is_some_and(|d| d.history.is_some())
                {
                    cx.notify()
                }
            }))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
            .on_mouse_down(MouseButton::Right, cx.listener(Self::mouse_down))
            .on_mouse_move(cx.listener(Self::mouse_move))
            .on_mouse_pressure(cx.listener(Self::pressure))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::mouse_up))
            .on_scroll(cx.listener(Self::wheel))
            .on_pinch(cx.listener(|ui, e: &PinchEvent, _, cx| {
                if ui.prefs.on("magnify") {
                    ui.zoom(ui.modes.zoom * (1. + e.delta));
                    cx.notify()
                }
            }))
            .on_drop(cx.listener(Self::drop_files))
            .on_drop(cx.listener(Self::drop_sidebar_file))
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, w, cx| {
                        if this.read(cx).comparing() {
                            // On window exit GPUI clears the hit test before element listeners run.
                            let editor = this.clone();
                            w.on_mouse_event(move |_: &gpui::MouseExitEvent, phase, _, cx| {
                                if phase == gpui::DispatchPhase::Bubble {
                                    editor.update(cx, |ui, cx| {
                                        if let Some(view) = &mut ui.plain_compare
                                            && view.hover(None)
                                        {
                                            cx.notify();
                                        }
                                    });
                                }
                            });
                        } else {
                            w.handle_input(
                                &focus,
                                ElementInputHandler::new(bounds, this.clone()),
                                cx,
                            );
                        }
                        this.update(cx, |ui, cx| {
                            ui.draw(Rect::from(bounds), &mut Brush { w, cx })
                        });
                    },
                )
                .size_full(),
            )
            .children(self.draggable_rows())
    }
}

impl Drop for Editor {
    fn drop(&mut self) {
        if let Some(id) = self.css_job.take() {
            mac::forget(id)
        }
        for job in self.jobs.drain(..) {
            mac::forget(job.id)
        }
        if let Some(stop) = self.quick_cancel.take() {
            stop.store(true, std::sync::atomic::Ordering::Relaxed)
        }
        if let Some(cancel) = self.side.cancel.take() {
            cancel.store(true, std::sync::atomic::Ordering::Relaxed)
        }
    }
}

impl Editor {
    fn receive_prefs(&mut self, w: &Window, cx: &mut Context<Self>) {
        let rt = cx.global::<Runtime>();
        if self.generation != rt.generation {
            self.generation = rt.generation;
            let old = self.prefs.clone();
            self.prefs = rt.prefs.clone();
            if !self.settings {
                self.pending_syntax.receive(&old, &mut self.prefs);
            }
            if old.get("exportList") != self.prefs.get("exportList")
                && self.last_export.as_ref().is_some_and(|(id, _)| {
                    crate::export::profiles::resolve(&self.prefs, id).is_none()
                })
            {
                self.last_export = None;
            }
            if old.get("zoom") != self.prefs.get("zoom") {
                self.modes.zoom = self.prefs.number("zoom") as f32 / 100.
            }
            if old.on("typewriter") != self.prefs.on("typewriter") {
                self.modes.writer = self.prefs.on("typewriter")
            }
            if old.on("focus") != self.prefs.on("focus") {
                self.modes.focus = self.prefs.on("focus")
            }
            if old.on("top") != self.prefs.on("top") && !self.settings {
                mac::invoke(Some(w), "top", json!({"on":self.prefs.on("top")}));
            }
            self.refresh_theme(w, cx);
            self.side.refresh = true;
            self.stats_version.0 = u64::MAX;
        }
    }
}
