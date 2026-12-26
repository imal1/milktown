use super::*;
use std::fs;
/// A run of digits sorts by integer value even if it is longer than a u64.
/// The original run length breaks ties for zero-padded names.
fn sort_name(s: &str, natural: bool) -> String {
    use std::fmt::Write;
    let name = s.to_lowercase();
    if !natural {
        return name;
    }
    let mut key = String::with_capacity(name.len());
    let mut rest = name.as_str();
    while let Some(pos) = rest.find(|ch: char| ch.is_ascii_digit()) {
        key.push_str(&rest[..pos]);
        rest = &rest[pos..];
        let len = rest.bytes().take_while(u8::is_ascii_digit).count();
        let value = rest[..len].trim_start_matches('0');
        let _ = write!(&mut key, "0{:06}{value}{len:06}", value.len());
        rest = &rest[len..];
    }
    key.push_str(rest);
    key
}
fn glob(pattern: &str, s: &str) -> bool {
    let (mut p, mut at) = (0, 0);
    let mut star = None;
    while at < s.len() {
        let c = s[at..].chars().next().unwrap();
        match pattern[p..].chars().next() {
            Some('*') => {
                p += 1;
                star = Some((p, at));
            }
            Some(q) if q == '?' || c == q => {
                at += c.len_utf8();
                p += q.len_utf8()
            }
            _ => {
                let Some((next, retry)) = star else {
                    return false;
                };
                let Some(ch) = s[retry..].chars().next() else {
                    return false;
                };
                p = next;
                at = retry + ch.len_utf8();
                star = Some((p, at));
            }
        }
    }
    pattern[p..].chars().all(|v| v == '*')
}
pub(super) struct Candidate {
    path: PathBuf,
    name: String,
    searchable: String,
}
impl Candidate {
    fn new(path: PathBuf) -> Self {
        Self {
            name: storage::name(&path).to_lowercase(),
            searchable: path.to_string_lossy().to_lowercase(),
            path,
        }
    }
}
struct Walker<'a> {
    prefs: &'a Prefs,
    kind: SideKind,
    expanded: &'a HashSet<PathBuf>,
    q: &'a str,
    pattern: Option<mac::Expression>,
    drafts: std::collections::HashMap<PathBuf, ropey::Rope>,
    out: Vec<SideEntry>,
    incomplete: bool,
    cancel: Option<&'a std::sync::atomic::AtomicBool>,
}
impl Walker<'_> {
    fn scan(&mut self, dir: &Path, depth: usize) {
        if depth > 48 || self.out.len() >= 50000 {
            self.incomplete = true;
            return;
        }
        if self
            .cancel
            .is_some_and(|v| v.load(std::sync::atomic::Ordering::Relaxed))
        {
            return;
        }
        let recursive = self.kind != SideKind::Files || !self.q.is_empty();
        let Ok(list) = fs::read_dir(dir) else {
            self.incomplete = true;
            return;
        };
        let mut entries: Vec<_> = list
            .flatten()
            .filter_map(|entry| {
                let path = entry.path();
                let file_type = entry.file_type().ok()?;
                let name = storage::name(&path);
                if !self.prefs.on("hidden") && name.starts_with('.') || file_type.is_symlink() {
                    return None;
                }
                let mode = self.prefs.get(if self.kind == SideKind::Files {
                    "treeFiles"
                } else {
                    "articleFiles"
                });
                let supported = storage::markdown(&path);
                if !file_type.is_dir()
                    && (!file_type.is_file()
                        || !supported && (mode == "Supported" || self.kind == SideKind::Search))
                {
                    return None;
                }
                if mode == "Custom" {
                    let mut included = false;
                    let mut whitelist = false;
                    for pattern in self
                        .prefs
                        .get(if self.kind == SideKind::Files {
                            "filter"
                        } else {
                            "articleFilter"
                        })
                        .split(',')
                        .map(str::trim)
                        .filter(|p| !p.is_empty())
                    {
                        if let Some(exclude) = pattern.strip_prefix('!') {
                            if glob(exclude, &name) {
                                return None;
                            }
                        } else {
                            whitelist = true;
                            included |= glob(pattern, &name)
                        }
                    }
                    if !file_type.is_dir() && whitelist && !included {
                        return None;
                    }
                }
                let time = match self.prefs.get("sort") {
                    "Modified" => entry.metadata().ok().and_then(|m| m.modified().ok()),
                    "Created" => entry.metadata().ok().and_then(|m| m.created().ok()),
                    _ => None,
                };
                Some((path, name, file_type.is_dir(), time))
            })
            .collect();
        let rev = self.prefs.on("reverse");
        let natural = self.prefs.get("sort") == "Natural";
        let group = self.prefs.on("groupFolders");
        entries.sort_by_cached_key(|(_, n, _, t)| (std::cmp::Reverse(*t), sort_name(n, natural)));
        if rev {
            entries.reverse()
        }
        if self.kind == SideKind::Search {
            entries.sort_by_key(|entry| entry.2);
        } else if group {
            entries.sort_by_key(|entry| !entry.2);
        }
        for (p, title, dir, _) in entries {
            if self.out.len() >= 50000 {
                self.incomplete = true;
                return;
            }
            if self
                .cancel
                .is_some_and(|v| v.load(std::sync::atomic::Ordering::Relaxed))
            {
                return;
            }
            if dir {
                if !recursive {
                    self.out.push(SideEntry {
                        path: Some(p.clone()),
                        text: title,
                        detail: String::new(),
                        mark: None,
                        depth,
                        dir: true,
                        offset: 0,
                        expandable: fs::read_dir(&p).is_ok_and(|mut entries| {
                            entries.any(|v| {
                                v.is_ok_and(|e| {
                                    self.prefs.on("hidden")
                                        || !e.file_name().to_string_lossy().starts_with('.')
                                })
                            })
                        }),
                    })
                }
                if recursive || self.expanded.contains(&p) {
                    self.scan(&p, depth + 1)
                }
                continue;
            }
            if self.kind == SideKind::Search {
                if self.q.is_empty() {
                    continue;
                }
                let disk;
                let text = if let Some(rope) = self.drafts.remove(&p) {
                    disk = rope.to_string();
                    disk.as_str()
                } else {
                    let Ok((data, _)) = storage::read_document(&p, None) else {
                        self.incomplete = true;
                        continue;
                    };
                    disk = data;
                    disk.strip_prefix('\u{feff}').unwrap_or(&disk)
                };
                let limit = 50000usize.saturating_sub(self.out.len());
                let Some(pattern) = &self.pattern else {
                    self.incomplete = true;
                    return;
                };
                let Some(found) = pattern.matches(text, limit + 1, None) else {
                    self.incomplete = true;
                    continue;
                };
                self.incomplete |= found.ranges.len() > limit;
                let mut previous = None;
                for r in found.ranges.into_iter().take(limit) {
                    if self
                        .cancel
                        .is_some_and(|flag| flag.load(std::sync::atomic::Ordering::Relaxed))
                    {
                        return;
                    }
                    let pos = r.start;
                    let same_line =
                        previous.is_some_and(|from: usize| !text[from..pos].contains(['\n', '\r']));
                    previous = Some(pos);
                    let start = text[..pos]
                        .char_indices()
                        .rev()
                        .take_while(|(_, c)| !matches!(c, '\n' | '\r'))
                        .take(24)
                        .last()
                        .map_or(pos, |(i, _)| i);
                    let end = text[start..]
                        .char_indices()
                        .take(140)
                        .take_while(|(_, c)| !matches!(c, '\n' | '\r'))
                        .last()
                        .map_or(start, |(i, c)| start + i + c.len_utf8());
                    let detail = text[start..end].to_owned();
                    let span = pos - start..r.end.min(end).max(pos) - start;
                    self.out.push(SideEntry {
                        path: Some(p.clone()),
                        text: title.clone(),
                        detail,
                        mark: Some(results::TextHit {
                            span,
                            end: r.end,
                            same_line,
                        }),
                        depth: 0,
                        dir: false,
                        offset: pos,
                        expandable: false,
                    });
                }
                continue;
            }
            if !self.q.is_empty() && !title.to_lowercase().contains(self.q) {
                continue;
            }
            self.out.push(SideEntry {
                path: Some(p),
                text: title,
                detail: String::new(),
                mark: None,
                depth: if recursive { 0 } else { depth },
                dir: false,
                offset: 0,
                expandable: false,
            })
        }
    }
}
impl Editor {
    pub(super) fn switch_side(&mut self, kind: SideKind) {
        self.side.pending_keys.clear();
        self.side.items.clear();
        if kind == SideKind::Search && self.side.kind != SideKind::Search {
            self.side.previous_kind = self.side.kind;
        }
        self.side.grouped = Default::default();
        self.side.previews = Default::default();
        self.side.kind = kind;
        self.side.open = true;
        self.side.reveal = kind == SideKind::Outline;
        self.side.scroll = 0.;
        self.side.index = None;
        self.side.refresh = true;
        self.side.search = kind == SideKind::Search;
        self.side.keyboard = false;
        self.field = None;
        self.set_field(SIDE, "");
        if self.side.search {
            self.field = Some(SIDE)
        }
    }
    pub(super) fn refresh_sidebar(&mut self, w: &Window, cx: &App) {
        self.side.refresh = false;
        self.side.request += 1;
        if let Some(cancel) = self.side.cancel.take() {
            cancel.store(true, std::sync::atomic::Ordering::Relaxed)
        }
        self.side.results = None;
        self.side.incomplete = false;
        let kind = self.side.kind;
        let flags = self.side.options;
        let expression = kind == SideKind::Search;
        let filter = if !self.side.search {
            String::new()
        } else if expression {
            self.fields[SIDE].value()
        } else {
            self.fields[SIDE].value().trim().to_lowercase()
        };
        if expression && self.side.items.is_empty() {
            self.side.grouped = Default::default();
        }
        self.side.options.invalid = expression
            && !filter.is_empty()
            && mac::Expression::compile(&filter, flags.regex, flags.words, flags.case).is_none();
        if self.side.options.invalid || (expression && filter.is_empty()) {
            self.side.items.clear();
            self.side.grouped = Default::default();
            self.side.pending_keys.clear();
            return;
        }
        if kind == SideKind::Outline {
            self.side.items.clear();
            let outline =
                self.theme
                    .counters
                    .outline(&self.doc.index, false, self.prefs.features());
            let mut hidden = 0u8;
            let collapsible = self.prefs.on("collapsible");
            let top = outline.iter().map(|(_, l, _)| *l).min().unwrap_or(1);
            for (i, (offset, level, title)) in outline.iter().enumerate() {
                if *level as usize > self.prefs.number("outlineLevel") {
                    continue;
                }
                if hidden > 0 && *level > hidden && filter.is_empty() {
                    continue;
                }
                hidden = if collapsible && self.side.folded.contains(offset) {
                    *level
                } else {
                    0
                };
                if !filter.is_empty() && !title.to_lowercase().contains(&filter) {
                    continue;
                }
                self.side.items.push(SideEntry {
                    path: None,
                    text: title.clone(),
                    detail: String::new(),
                    mark: None,
                    depth: level.saturating_sub(top) as usize,
                    dir: false,
                    offset: *offset,
                    expandable: collapsible
                        && outline.get(i + 1).is_some_and(|(_, l, _)| {
                            l > level && *l as usize <= self.prefs.number("outlineLevel")
                        }),
                })
            }
        } else if let Some(root) = self.file.folder.clone() {
            let (tx, rx) = std::sync::mpsc::channel();
            let request = self.side.request;
            let expanded = self.side.expanded.clone();
            let prefs = self.prefs.clone();
            let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            self.side.cancel = Some(cancel.clone());
            self.side.results = Some(rx);
            let mut drafts = std::collections::HashMap::new();
            if kind == SideKind::Search {
                let mut snapshot = |ed: &Editor| {
                    if let Some(path) = &ed.file.path
                        && path.starts_with(&root)
                    {
                        drafts.insert(path.clone(), ed.doc.snapshot());
                    }
                };
                snapshot(self);
                for other in cx
                    .windows()
                    .into_iter()
                    .filter(|v| v.window_id() != w.window_handle().window_id())
                {
                    if let Some(handle) = other.downcast::<Editor>()
                        && let Ok(ed) = handle.read(cx)
                    {
                        snapshot(ed);
                    }
                }
            }
            let run = move || {
                if !filter.is_empty() {
                    std::thread::sleep(Duration::from_millis(70))
                }
                let mut walker = Walker {
                    prefs: &prefs,
                    kind,
                    expanded: &expanded,
                    q: &filter,
                    pattern: if expression {
                        mac::Expression::compile(&filter, flags.regex, flags.words, flags.case)
                    } else {
                        None
                    },
                    drafts,
                    out: vec![],
                    incomplete: false,
                    cancel: Some(&cancel),
                };
                if !cancel.load(std::sync::atomic::Ordering::Relaxed)
                    && (kind != SideKind::Search || !filter.is_empty())
                {
                    walker.scan(&root, 0);
                    if kind == SideKind::Articles && !prefs.on("groupFolders") {
                        let sort = prefs.get("sort");
                        walker.out.sort_by_cached_key(|entry| {
                            let date = entry.path.as_deref().and_then(|path| match sort {
                                "Modified" => fs::metadata(path).ok()?.modified().ok(),
                                "Created" => fs::metadata(path).ok()?.created().ok(),
                                _ => None,
                            });
                            (
                                std::cmp::Reverse(date),
                                sort_name(&entry.text, sort == "Natural"),
                            )
                        });
                        if prefs.on("reverse") {
                            walker.out.reverse()
                        }
                    }
                }
                let _ = tx.send((
                    request,
                    SideResults {
                        items: walker.out,
                        incomplete: walker.incomplete,
                    },
                ));
            };
            if self.test {
                run();
                if let Ok((_, items)) = self.side.results.take().unwrap().recv() {
                    self.accept_rows(items);
                }
            } else {
                std::thread::spawn(run);
            }
        } else {
            self.side.items.clear();
            self.side.grouped = Default::default();
        }
    }
    pub(super) fn sidebar_ui(&mut self, b: &mut Brush) {
        if self.side.refresh {
            self.refresh_sidebar(b.w, b.cx)
        }
        let t = &self.theme;
        let w = self.side.width;
        let h = self.screen.h;
        let kind = self.side.kind;
        if kind == SideKind::Search {
            self.folder_results(b);
            return;
        }
        let tree = kind == SideKind::Files;
        let article = kind == SideKind::Articles;
        let show_tools = self.mouse.0 >= 0. && self.mouse.0 < w
            || self.overlay.popup.as_ref().is_some_and(|p| p.locations);
        let file_ink = mix(t.aside, t.fg, 0.66);
        let controls = mix(t.aside, t.fg, 0.80);
        b.fill(Rect::new(0., 0., w, h), t.aside);
        b.fill(Rect::new(w - 1., 0., 1., h), mix(t.aside, t.fg, 0.1));
        let mut y = 40.;
        if self.side.search {
            self.draw_field(
                b,
                SIDE,
                Rect::new(12., y, w - 54., 29.),
                self.tr("Search", "搜索"),
            );
            self.button(
                b,
                Rect::new(w - 38., y, 28., 28.),
                "side-clear",
                "xmark",
                false,
            );
            y += 39.;
        } else {
            let title = match kind {
                SideKind::Outline => self.tr("OUTLINE", "大纲"),
                SideKind::Files => self.tr("FILES", "文件"),
                SideKind::Articles => self.tr("ARTICLES", "文档列表"),
                SideKind::Search => self.tr("SEARCH", "搜索"),
            };
            let row = Rect::new(12., 27., w - 24., 28.);
            b.label_face(
                row.slide(0., -1.),
                title,
                14.,
                t.fg,
                gpui::font("Open Sans"),
                1,
            );
            if self.hover == "side-mode" && kind == SideKind::Outline {
                b.icon(
                    Rect::new(row.right() - 25., row.y, 20., 28.),
                    "chevron.down",
                    11.,
                    t.muted,
                )
            }
            self.hit(row, "side-mode");
            y = if tree || article { 60. } else { 63. };
            if kind != SideKind::Outline && show_tools {
                let left = Rect::new(6., 25., 28., 28.);
                let right = Rect::new(w - 34., 25., 28., 28.);
                for (rect, id, symbol) in [
                    (left, "outline", "list.bullet"),
                    (right, "search", "magnifyingglass"),
                ] {
                    if self.hover == id {
                        b.round(
                            rect.inset(1.),
                            5.,
                            mix(self.theme.aside, self.theme.fg, 0.065),
                        );
                    }
                    if id == "outline" {
                        for n in 0..3 {
                            let y = 34.5 + n as f32 * 4.4;
                            b.round(Rect::new(13., y - 0.9, 1.8, 1.8), 0.9, controls);
                            b.round(Rect::new(16., y - 0.75, 11., 1.5), 0.75, controls);
                        }
                    } else {
                        b.icon(rect.slide(0., -1.), symbol, 15., controls);
                    }
                    self.hit(rect, id);
                }
            }
        }
        if tree && let Some(root) = self.file.folder.as_ref() {
            let r = Rect::new(7., y, w - 14., 30.);
            if self.hover == "folder-menu" {
                b.round(r, 4., mix(self.theme.aside, self.theme.fg, 0.05));
            }
            b.file_glyph(16., y + 15., file_ink, true);
            b.label_face(
                Rect::new(33., y, w - 46., 29.),
                &storage::name(root),
                14.,
                file_ink,
                gpui::font("Open Sans"),
                0,
            );
            self.hit(r, "folder-menu");
            y += 30.;
        }
        let area = Rect::new(
            0.,
            y,
            w,
            h - y
                - if kind == SideKind::Outline {
                    40.
                } else if article && !show_tools {
                    0.
                } else {
                    34.
                },
        );
        self.side.area = area;
        let row_h = self.side.row_height();
        self.side.max_scroll = (row_h * self.side.items.len() as f32 - area.h + 9.).max(0.);
        self.side.scroll = self.side.scroll.min(self.side.max_scroll);
        let current = if kind == SideKind::Outline && self.prefs.on("currentHeading") {
            let at = self.outline_position();
            self.side
                .items
                .partition_point(|item| item.offset <= at)
                .checked_sub(1)
        } else {
            None
        };
        if self.side.reveal && self.side.results.is_none() {
            self.side.reveal = false;
            let highlighted = if self.side.keyboard {
                self.side.index
            } else {
                current
            };
            if let Some(index) = highlighted.or_else(|| {
                self.side
                    .items
                    .iter()
                    .position(|item| item.path.is_some() && item.path == self.file.path)
            }) {
                let pos = index as f32 * row_h;
                self.side.scroll = self
                    .side
                    .scroll
                    .min(pos)
                    .max(pos + row_h - area.h)
                    .clamp(0., self.side.max_scroll);
            }
        }
        if article {
            self.request_previews(b.w, b.cx);
        }
        let t = &self.theme;
        b.clip(area, |b| {
            let start = (self.side.scroll / row_h).floor() as usize;
            for (i, item) in self.side.items.iter().enumerate().skip(start) {
                let row = Rect::new(7., y + i as f32 * row_h - self.side.scroll, w - 14., row_h);
                if row.y > area.bottom() {
                    break;
                }
                let id = format!("side:{i}");
                let active = if self.side.keyboard {
                    self.side.index == Some(i)
                } else if item.path.is_some() {
                    self.file.path == item.path
                } else {
                    current == Some(i)
                };
                let col = if active && self.side.keyboard {
                    0xffffff
                } else if article && !active {
                    mix(t.aside, t.fg, 0.8)
                } else if tree && !active && self.hover != id {
                    file_ink
                } else {
                    t.fg
                };
                if active && (kind != SideKind::Outline || self.side.keyboard) || self.hover == id {
                    b.round(
                        row,
                        5.,
                        if self.side.keyboard && active {
                            t.focus
                        } else {
                            mix(t.aside, t.fg, if active { 0.09 } else { 0.048 })
                        },
                    )
                }
                let mut x = if tree {
                    16. + item.depth as f32 * 16.
                } else {
                    (if kind == SideKind::Outline { 32. } else { 10. }) + item.depth as f32 * 14.
                };
                let hit = Rect::new(
                    row.x,
                    row.y.max(y),
                    row.w,
                    row.bottom().min(area.bottom()) - row.y.max(y),
                );
                self.hits.push(Hit { r: hit, id });
                if item.expandable {
                    let expanded = if let Some(path) = &item.path {
                        self.side.expanded.contains(path)
                    } else {
                        !self.side.folded.contains(&item.offset)
                    };
                    let ar = Rect::new(x, row.y, 16., row_h);
                    if tree {
                        b.disclosure(x + 10., row.y + row_h / 2., col, expanded);
                    } else {
                        b.icon(
                            ar,
                            if expanded {
                                "chevron.down"
                            } else {
                                "chevron.right"
                            },
                            10.,
                            if active { col } else { t.muted },
                        );
                    }
                    self.hits.push(Hit {
                        r: Rect::new(x, hit.y, 16., hit.h),
                        id: format!("fold:{i}"),
                    });
                }
                x += 16.;
                if tree {
                    b.file_glyph(x, row.y + row_h / 2., col, item.dir);
                    x += if item.dir { 17. } else { 16. };
                }
                if article {
                    self.side.previews.draw(
                        b,
                        row,
                        item,
                        col,
                        if active && self.side.keyboard {
                            col
                        } else {
                            mix(t.aside, t.fg, 0.65)
                        },
                        t,
                    );
                } else {
                    let outline = kind == SideKind::Outline;
                    let mut face = gpui::font("Open Sans");
                    if outline && active {
                        face.weight = gpui::FontWeight::BOLD
                    }
                    b.label_face(
                        Rect::new(x, row.y, w - x - 11., if tree { row_h - 1. } else { row_h }),
                        &item.text,
                        14.,
                        col,
                        face,
                        0,
                    )
                }
            }
        });
        if self.side.items.is_empty() && self.side.results.is_none() {
            if kind != SideKind::Outline && self.file.folder.is_none() {
                self.text_button(
                    b,
                    Rect::new(21., y + 33., w - 42., 27.),
                    "folder",
                    self.tr("Open Folder…", "打开文件夹…"),
                    false,
                )
            } else {
                b.center(
                    Rect::new(6., y + 24., w - 12., 27.),
                    if kind == SideKind::Outline {
                        self.tr("No headings", "暂无标题")
                    } else if self.side.incomplete {
                        self.tr("Search incomplete", "搜索未完成")
                    } else if kind == SideKind::Search && self.fields[SIDE].value().is_empty() {
                        self.tr("Search in folder", "在文件夹中搜索")
                    } else {
                        self.tr("No matches", "无匹配项")
                    },
                    13.,
                    t.muted,
                )
            }
        }
        if self.side.max_scroll > 0. && area.contains(self.mouse.0, self.mouse.1) {
            let hh = area.h * area.h / (area.h + self.side.max_scroll);
            b.round(
                Rect::new(
                    w - 6.,
                    area.y + (area.h - hh) * self.side.scroll / self.side.max_scroll,
                    4.,
                    hh,
                ),
                2.,
                mix(self.theme.fg, self.theme.aside, 0.66),
            )
        }
        if kind != SideKind::Outline {
            if show_tools {
                self.location_footer(b, controls)
            }
        } else if show_tools {
            b.fill(Rect::new(0., h - 40., w, 0.65), self.theme.rule);
            for (i, (id, icon)) in [
                ("folder", "folder"),
                ("new-file", "square.and.pencil"),
                (
                    if kind == SideKind::Outline {
                        "side-filter"
                    } else {
                        "search"
                    },
                    "magnifyingglass",
                ),
                (
                    if kind == SideKind::Articles {
                        "files"
                    } else {
                        "articles"
                    },
                    if kind == SideKind::Articles {
                        "list.bullet.indent"
                    } else {
                        "list.bullet.rectangle"
                    },
                ),
                ("folder-menu", "ellipsis.circle"),
            ]
            .iter()
            .enumerate()
            {
                self.button(
                    b,
                    Rect::new(8. + i as f32 * (w - 16.) / 5., h - 35., (w - 16.) / 5., 30.),
                    id,
                    icon,
                    false,
                );
            }
        }
        self.hit(Rect::new(w - 3., 0., 6., h), "divider")
    }
    pub(super) fn file_list_focused(&self) -> bool {
        self.side.open
            && self.side.keyboard
            && self.field.is_none()
            && matches!(self.side.kind, SideKind::Files | SideKind::Articles)
            && self.overlay.dialog.is_none()
    }

    fn select_side_row(&mut self, i: usize) {
        let s = &mut self.side;
        if s.items.is_empty() {
            return;
        }
        let i = i.min(s.items.len() - 1);
        s.index = Some(i);
        s.keyboard = true;
        if s.kind == SideKind::Search {
            s.reveal_result(i);
        } else {
            s.reveal = true;
        }
    }

    pub(super) fn navigate_side(
        &mut self,
        id: &str,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let focused = self.file_list_focused();
        if focused && self.tree_clipboard_key(id, w, cx) {
            return true;
        }
        if self.field != Some(SIDE) && !focused {
            return false;
        }
        // The file scan runs on a worker. In particular the second Right in
        // Right, Right, Return must see the newly expanded directory.
        if matches!(id, "up" | "down" | "pageup" | "pagedown" | "enter")
            || focused
                && matches!(
                    id,
                    "left" | "right" | "home" | "end" | "top-doc" | "bottom-doc"
                )
        {
            if self.side.refresh {
                self.refresh_sidebar(w, cx);
            }
            if self.side.results.is_some() {
                let queue = &mut self.side.pending_keys;
                if queue.len() < 96 && !queue.last().is_some_and(|s| s == "enter") {
                    queue.push(id.to_owned());
                }
                return true;
            }
        }
        let s = &self.side;
        let i = s.index.unwrap_or(0);
        match id {
            "up" | "down" | "pageup" | "pagedown" => {
                let step = if id.starts_with("page") {
                    ((s.area.h / s.row_height()).floor() as isize - 1).max(1)
                } else {
                    1
                };
                let next = s.index.map_or(0, |i| {
                    i.saturating_add_signed(if id.ends_with("up") { -step } else { step })
                });
                self.select_side_row(next);
            }
            "enter" => self.side_select(i, false, w, cx),
            _ if !focused => return false,
            "home" | "top-doc" => self.select_side_row(0),
            "end" | "bottom-doc" => self.select_side_row(s.items.len().saturating_sub(1)),
            "left" | "right" => {
                if s.kind != SideKind::Files {
                    return true;
                }
                let Some(item) = s.items.get(i) else {
                    return true;
                };
                let right = id == "right";
                let expanded =
                    item.dir && item.path.as_ref().is_some_and(|p| s.expanded.contains(p));
                if item.dir && expanded != right {
                    self.side_select(i, false, w, cx);
                } else if right
                    && expanded
                    && s.items.get(i + 1).is_some_and(|v| v.depth > item.depth)
                {
                    self.select_side_row(i + 1);
                } else if !right
                    && let Some(parent) = s.items[..i]
                        .iter()
                        .rposition(|v| v.dir && v.depth < item.depth)
                {
                    self.select_side_row(parent);
                }
            }
            "tab" | "backtab" => self.side.keyboard = false,
            "select-all" | "select-block" | "select-word" | "select-style" | "select-line"
            | "word-left" | "word-right" | "soft" | "copy" | "cut" | "paste" => (),
            _ if id.starts_with("extend-") || self.disabled(id) => (),
            _ => return false,
        }
        true
    }

    pub(super) fn side_select(
        &mut self,
        i: usize,
        fold: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(item) = self.side.items.get(i).cloned() else {
            return;
        };
        self.side.index = Some(i);
        self.side.pending_keys.clear();
        self.side.keyboard = false;
        if item.dir {
            self.field = None;
            self.side.keyboard = true;
            let p = item.path.unwrap();
            if !self.side.expanded.remove(&p) {
                self.side.expanded.insert(p);
            }
            self.side.refresh = true;
        } else if fold {
            if !self.side.folded.remove(&item.offset) {
                self.side.folded.insert(item.offset);
            }
            self.side.refresh = true;
        } else if let Some(p) = item.path {
            self.field = None;
            if storage::markdown(&p) {
                if self.side.kind == SideKind::Search {
                    self.side.reveal_result(i);
                    self.jump_after = Some((p.clone(), Destination::Offset(item.offset)))
                }
                self.open_path(p, w, cx)
            } else {
                mac::open(&p)
            }
        } else {
            self.goto(item.offset, w, cx)
        }
    }
    pub(super) fn side_menu(&mut self, id: &str, cx: &App) {
        if self.side.kind == SideKind::Outline {
            let mut choices = Vec::new();
            let collapsible = self.prefs.on("collapsible");
            for (key, en, zh, icon) in [
                (
                    "highlight-current",
                    "Highlight Current Heading",
                    "定位到当前标题",
                    "scope",
                ),
                (
                    "side-filter",
                    "Search Headings",
                    "查找标题",
                    "magnifyingglass",
                ),
                ("-", "", "", ""),
                ("flat-outline", "Flat Outline", "平铺大纲", ""),
                ("fold-outline", "Collapsible Outline", "可折叠大纲", ""),
                (
                    "side-expand",
                    "Expand All",
                    "全部展开",
                    "arrow.up.left.and.arrow.down.right",
                ),
                (
                    "side-collapse",
                    "Collapse All",
                    "全部折叠",
                    "arrow.down.right.and.arrow.up.left",
                ),
                ("-", "", "", ""),
                ("files", "File Tree", "文档树", "folder"),
                ("articles", "Articles", "文档列表", "doc.text"),
            ] {
                let mut item = Choice::new(key, self.tr(en, zh), icon);
                item.checked =
                    key == "flat-outline" && !collapsible || key == "fold-outline" && collapsible;
                item.enabled = collapsible || !matches!(key, "side-expand" | "side-collapse");
                choices.push(item);
            }
            self.popup(choices, self.mouse);
            return;
        }
        let path = id
            .strip_prefix("side:")
            .and_then(|s| s.parse::<usize>().ok())
            .and_then(|i| self.side.items.get(i))
            .and_then(|item| item.path.clone());
        self.context_path = path.clone().or_else(|| self.file.folder.clone());
        let mut choices = vec![];
        if let Some(p) = &self.context_path
            && p.is_dir()
        {
            let pinned = storage::pinned().contains(p);
            let (id, en, zh, symbol) = if pinned {
                ("unpin", "Unpin Folder", "取消固定文件夹", "pin.slash")
            } else {
                ("pin", "Pin Folder", "固定文件夹", "pin")
            };
            choices.push(Choice::new(
                &format!("{id}:{}", p.display()),
                self.tr(en, zh),
                symbol,
            ));
        }
        if path.is_some() {
            choices.push(Choice::new(
                "side-open",
                self.tr("Open in New Window", "在新窗口中打开"),
                "macwindow",
            ));
            choices.push(Choice::new(
                "side-reveal",
                self.tr("Reveal in Finder", "在访达中显示"),
                "folder",
            ));
            if let Some(selected) = path.as_deref() {
                let name = storage::name(selected);
                let mut copy = Choice::new(
                    "side-copy-file",
                    &format!("{} “{name}”", self.tr("Copy", "复制")),
                    "doc.on.doc",
                );
                copy.key = "⌘C".to_owned();
                choices.push(copy);
                for (id, en, zh) in [
                    ("side-copy-menu", "Copy To", "复制到"),
                    ("side-move-menu", "Move To", "移动到"),
                ] {
                    let mut item = Choice::new(id, self.tr(en, zh), "folder");
                    item.key = "›".to_owned();
                    choices.push(item);
                }
            }
            choices.push(Choice::new(
                "side-copy",
                self.tr("Copy Path", "复制路径"),
                "doc.on.doc",
            ));
            choices.push(Choice::new(
                "side-duplicate",
                self.tr("Duplicate", "制作副本"),
                "plus.square.on.square",
            ));
            choices.push(Choice::new(
                "side-rename",
                self.tr("Rename…", "重命名…"),
                "pencil",
            ));
            choices.push(Choice::new(
                "side-info",
                self.tr("Get Info", "显示简介"),
                "info.circle",
            ));
            choices.push(Choice::new(
                "side-trash",
                self.tr("Move to Trash…", "移到废纸篓…"),
                "trash",
            ));
            choices.push(Choice::separator());
        }
        if self.context_path.is_some() && mac::call("has-file-list", json!({})) == true {
            let mut paste = Choice::new(
                "side-paste-files",
                self.tr("Paste Items", "粘贴项目"),
                "doc.on.clipboard",
            );
            paste.key = "⌘V".to_owned();
            choices.push(paste);
        }
        let mut undo = Choice::new(
            "side-undo",
            self.tr("Undo File Operation", "撤销文件操作"),
            "arrow.uturn.backward",
        );
        undo.enabled = cx.global::<Runtime>().last_file_change.is_some();
        choices.push(undo);
        for (id, en, zh, icon) in [
            ("new-file", "New File…", "新建文件…", "doc.badge.plus"),
            (
                "new-folder",
                "New Folder…",
                "新建文件夹…",
                "folder.badge.plus",
            ),
            ("folder", "Open Folder…", "打开文件夹…", "folder"),
            ("articles", "File List", "文章列表", "list.bullet.rectangle"),
            ("files", "File Tree", "文件树", "list.bullet.indent"),
            ("recent-folders", "Recent Locations", "最近位置", "clock"),
            (
                "side-filter",
                "Filter Names",
                "按名称筛选",
                "line.3.horizontal.decrease.circle",
            ),
            ("sort-menu", "Sort By", "排序方式", "arrow.up.arrow.down"),
            ("pref:hidden", "Show Hidden Files", "显示隐藏文件", "eye"),
            (
                "side-collapse",
                "Collapse All",
                "全部折叠",
                "arrow.up.left.and.arrow.down.right",
            ),
        ] {
            let mut c = Choice::new(id, self.tr(en, zh), icon);
            c.checked = matches!(id, "pref:hidden") && self.prefs.on("hidden")
                || id == "files" && self.side.kind == SideKind::Files
                || id == "articles" && self.side.kind == SideKind::Articles;
            choices.push(c)
        }
        self.popup(choices, self.mouse)
    }
    pub(super) fn recent_folders(&mut self) {
        let pins = storage::pinned();
        let mut choices = Vec::new();
        for path in storage::recent_and_pinned() {
            let pinned = pins.contains(&path);
            if !pinned && !path.is_dir() {
                continue;
            }
            let title = storage::name(&path);
            let id = format!("location:{}", path.display());
            let item = Choice::new(&id, &title, if pinned { "pin.fill" } else { "folder" });
            choices.push(item);
        }
        if !choices.is_empty() {
            choices.push(Choice::separator())
        }
        choices.push(self.option("folder"));
        choices.push(Choice::new(
            "clear_recent",
            self.tr("Clear Menu", "清除菜单"),
            "",
        ));
        self.popup(choices, (14., self.screen.h - 37.))
    }
    pub(super) fn start_quick(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        use std::sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        };
        self.stop_quick();
        self.overlay.quick = true;
        self.set_field(QUICK, "");
        self.field = Some(QUICK);
        self.quick_catalog = storage::recent_and_pinned()
            .into_iter()
            .filter(|p| p.exists())
            .map(Candidate::new)
            .collect();
        self.overlay.recent_count = self.quick_catalog.len();
        self.quick_matches();
        let Some(root) = self.file.folder.clone() else {
            return;
        };
        let prefs = self.prefs.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        self.quick_cancel = Some(cancel.clone());
        cx.spawn_in(w, async move |this, app| {
            let signal = cancel.clone();
            let entries = app
                .background_executor()
                .spawn(async move {
                    let expanded = HashSet::new();
                    let mut walker = Walker {
                        prefs: &prefs,
                        kind: SideKind::Articles,
                        expanded: &expanded,
                        q: "",
                        pattern: None,
                        drafts: Default::default(),
                        out: Vec::new(),
                        incomplete: false,
                        cancel: Some(&signal),
                    };
                    walker.scan(&root, 0);
                    walker
                        .out
                        .into_iter()
                        .filter_map(|item| item.path)
                        .map(Candidate::new)
                        .collect::<Vec<_>>()
                })
                .await;
            if cancel.load(Ordering::Relaxed) {
                return;
            }
            let _ = this.update_in(app, |ui, _, cx| {
                if !ui.overlay.quick {
                    return;
                }
                ui.quick_cancel = None;
                let seen = ui
                    .quick_catalog
                    .iter()
                    .map(|v| v.path.clone())
                    .collect::<HashSet<_>>();
                ui.quick_catalog
                    .extend(entries.into_iter().filter(|v| !seen.contains(&v.path)));
                let current = if ui.overlay.quick_highlight {
                    ui.overlay.candidates.get(ui.overlay.quick_index).cloned()
                } else {
                    None
                };
                ui.quick_matches();
                if let Some(path) = current
                    && let Some(index) = ui.overlay.candidates.iter().position(|v| v == &path)
                {
                    ui.overlay.quick_index = index;
                    ui.overlay.quick_highlight = true;
                }
                cx.notify()
            });
        })
        .detach()
    }
    pub(super) fn stop_quick(&mut self) {
        if let Some(cancel) = self.quick_cancel.take() {
            cancel.store(true, std::sync::atomic::Ordering::Relaxed)
        }
        self.overlay.quick = false;
        self.quick_catalog.clear();
        self.overlay.candidates.clear();
        if self.field == Some(QUICK) {
            self.field = None
        }
    }
    pub(super) fn quick_matches(&mut self) {
        let q = self.fields[QUICK].value().trim().to_lowercase();
        let mut paths: Vec<_> = self
            .quick_catalog
            .iter()
            .enumerate()
            .filter_map(|(index, v)| {
                let key = if q.is_empty() {
                    0
                } else if let Some(i) = v.name.find(&q) {
                    if index < self.overlay.recent_count {
                        1
                    } else {
                        1 + i
                    }
                } else if v.searchable.contains(&q) {
                    1000
                } else {
                    let mut it = v.name.chars();
                    if !q.chars().all(|ch| it.any(|c| c == ch)) {
                        return None;
                    }
                    2000
                };
                Some(((index >= self.overlay.recent_count, key), &v.path))
            })
            .collect();
        paths.sort_by_key(|(k, _)| *k);
        self.overlay.quick_recent = paths.partition_point(|((other, _), _)| !*other).min(500);
        self.overlay.quick_highlight = false;
        self.overlay.candidates = paths
            .into_iter()
            .take(500)
            .map(|(_, p)| p.clone())
            .collect();
        self.overlay.quick_index = 0;
    }
}

impl Editor {
    fn outline_position(&self) -> usize {
        let cursor = self.doc.cursor();
        let y = self.page.caret(cursor).y - self.scroll;
        if y >= 0. && y < self.view.h || self.scroll <= 0. {
            return cursor;
        }
        let n = self
            .page
            .positions
            .partition_point(|&top| top <= self.scroll + self.view.h * 0.17)
            .saturating_sub(1);
        self.doc.line_bounds(n).start
    }
    pub(super) fn reveal_document(&mut self, kind: SideKind) {
        let Some(path) = self.file.path.clone() else {
            return;
        };
        if self
            .file
            .folder
            .as_deref()
            .is_none_or(|dir| !path.starts_with(dir))
        {
            self.file.folder = path.parent().map(Path::to_owned);
            self.side.expanded.clear();
        }
        self.switch_side(kind);
        self.side.reveal = true;
        if let Some(root) = &self.file.folder {
            for dir in path
                .ancestors()
                .skip(1)
                .take_while(|d| d.starts_with(root) && *d != root)
            {
                self.side.expanded.insert(dir.to_path_buf());
            }
        }
    }
    pub(super) fn outline_popover(&mut self) {
        let outline = self
            .theme
            .counters
            .outline(&self.doc.index, false, self.prefs.features());
        let mut choices = Vec::new();
        let at = self.outline_position();
        let hot = outline.partition_point(|v| v.0 <= at).checked_sub(1);
        let min = outline.iter().map(|t| t.1).min().unwrap_or(1);
        for (i, (p, level, title)) in outline.into_iter().enumerate() {
            if level as usize > self.prefs.number("outlineLevel") {
                continue;
            }
            let indent = "　".repeat(level.saturating_sub(min) as usize);
            let mut item = Choice::new(&format!("goto:{p}"), &format!("{indent}{title}"), "");
            item.checked = Some(i) == hot;
            choices.push(item);
        }
        if choices.is_empty() {
            let mut c = Choice::new("noop", self.tr("No headings", "暂无标题"), "");
            c.enabled = false;
            choices.push(c);
        }
        choices.push(Choice::separator());
        choices.push(Choice::new(
            "outline",
            self.tr("Outline in Sidebar", "在侧边栏中显示大纲"),
            "sidebar.left",
        ));
        self.popup(choices, (self.screen.w - 260., 32.));
        if let Some(pop) = &mut self.overlay.popup {
            pop.scroll = (pop.hot as f32 * 26. - 360.).max(0.)
        }
    }
}

impl Editor {
    fn location_footer(&mut self, b: &mut Brush, ink: u32) {
        let w = self.side.width;
        let y = self.screen.h - 34.;
        let bg = self.theme.aside;
        let fg = self.theme.fg;
        b.fill(Rect::new(0., y, w, 1.), mix(bg, fg, 0.06));
        let active = Rect::new(28., y, w - 56., 34.);
        b.fill(
            active,
            mix(
                bg,
                fg,
                if self.hover == "locations" {
                    0.13
                } else {
                    0.068
                },
            ),
        );
        let plus = Rect::new(0., y, 28., 34.);
        let list = Rect::new(w - 28., y, 28., 34.);
        b.fill(Rect::new(8., y + 18., 12., 1.), ink);
        b.fill(Rect::new(13.5, y + 12.5, 1., 12.), ink);
        let title = self
            .file
            .folder
            .as_deref()
            .map(storage::name)
            .unwrap_or_else(|| self.tr("Open Folder…", "打开文件夹…").to_owned());
        b.label_face(
            Rect::new(35., y + 2., w - 90., 34.),
            &title,
            12.,
            ink,
            gpui::font("Open Sans"),
            1,
        );
        for i in 0..3 {
            b.round(
                Rect::new(w - 39.5, y + 12. + i as f32 * 4.5, 3., 3.),
                1.5,
                ink,
            );
        }
        let article = self.side.kind == SideKind::Articles;
        if article {
            b.icon(list, "list.bullet.indent", 14., ink)
        } else {
            b.stroke(Rect::new(w - 20., y + 12., 11., 12.), 0., bg, ink, 0.9);
            for i in 1..=2 {
                b.fill(Rect::new(w - 20., y + 12. + 4. * i as f32, 11., 0.9), ink);
            }
        }
        self.hit(plus, "root-new");
        self.hit(active, "locations");
        self.hit(list, if article { "files" } else { "articles" });
    }
}

#[cfg(test)]
mod tests {
    use super::glob;
    #[test]
    fn expanding_lowercase_preserves_search_positions() {
        let text = "İ · 你好 🍃";
        assert_eq!(
            crate::mac::Expression::compile("你好", false, false, false)
                .unwrap()
                .matches(text, 50, None)
                .unwrap()
                .ranges[0]
                .start,
            text.find('你').unwrap()
        );
    }
    #[test]
    fn all_or_nothing_regex_and_utf16_captures() {
        use crate::mac::Expression;
        let text = "🫧 渐行渐远 🍃\r\n中文 🍃";
        let expr = Expression::compile("(\\S+) (🍃)", true, false, false).unwrap();
        let found = expr.matches(text, 12, Some("$2 $1")).unwrap();
        assert_eq!(found.replacements, ["🍃 渐行渐远", "🍃 中文"]);
        assert_eq!(&text[found.ranges[1].clone()], "中文 🍃");
        assert_eq!(expr.matches(text, 1, None).unwrap().ranges.len(), 1);
        let expensive = Expression::compile("prefix|(a+)+$", true, false, true).unwrap();
        let worst = format!("prefix {}!", "a".repeat(96));
        let start = std::time::Instant::now();
        assert!(expensive.matches(&worst, 20, Some("$0!")).is_none());
        assert!(start.elapsed().as_secs() < 3);
    }
    #[test]
    fn separate_file_tree_and_library_filters() -> std::io::Result<()> {
        use super::*;
        let dir = std::env::temp_dir().join(format!(
            "milktown-tree-{}-{}",
            std::process::id(),
            storage::now()
        ));
        fs::create_dir(&dir)?;
        for f in [
            "notes.md",
            "draft-a.md",
            "memo.txt",
            "foo.css",
            ".invisible.md",
        ] {
            fs::write(dir.join(f), "# Notes\n")?;
        }
        let mut prefs = Prefs::default();
        prefs.set("treeFiles", "Custom");
        prefs.set("articleFiles", "Custom");
        prefs.set("filter", "*.md,!draft-*");
        prefs.set("articleFilter", "*.txt");
        let read = |kind| {
            let mut walk = Walker {
                prefs: &prefs,
                kind,
                expanded: &HashSet::new(),
                q: "",
                pattern: None,
                drafts: Default::default(),
                out: Vec::new(),
                incomplete: false,
                cancel: None,
            };
            walk.scan(&dir, 0);
            walk.out
                .into_iter()
                .filter_map(|item| item.path)
                .collect::<Vec<_>>()
        };
        let tree = read(SideKind::Files);
        let articles = read(SideKind::Articles);
        fs::remove_dir_all(&dir)?;
        assert_eq!(tree, [dir.join("notes.md")]);
        assert_eq!(articles, [dir.join("memo.txt")]);
        Ok(())
    }
    #[test]
    fn natural_order_with_wide_numbers_and_zeroes() {
        let mut names = [
            "笔记10",
            "笔记02",
            "笔记8",
            "笔记1",
            "笔记99999999999999999999",
            "笔记2",
            "笔记100000000000000000000",
        ];
        names.sort_by_cached_key(|s| super::sort_name(s, true));
        assert_eq!(
            names,
            [
                "笔记1",
                "笔记2",
                "笔记02",
                "笔记8",
                "笔记10",
                "笔记99999999999999999999",
                "笔记100000000000000000000"
            ]
        );
        names.sort_by_cached_key(|s| super::sort_name(s, false));
        assert_eq!(names[0], "笔记02");
    }
    #[test]
    fn file_name_globs() {
        for (mask, name, yes) in [
            ("*.md", "a.dot.md", true),
            ("*t*.*", "readme.txt", false),
            ("*.?d", "手记.md", true),
            ("?**x?", "雨天x季", true),
            ("a*", "a", true),
            ("*", "", true),
            ("*.md", "x.md.z", false),
        ] {
            assert_eq!(glob(mask, name), yes, "{mask} and {name}")
        }
    }
}
