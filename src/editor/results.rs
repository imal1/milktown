use super::*;

const STEP: f32 = 20.;
const PREVIEW: usize = 2;
const HEAD: f32 = 31.;
const GAP: f32 = 6.;

#[derive(Clone)]
pub(super) struct TextHit {
    pub(super) span: Range<usize>,
    pub(super) end: usize,
    pub(super) same_line: bool,
}

#[derive(Default, Clone, Copy)]
struct Expansion {
    folded: bool,
    all: bool,
}

struct FileMatches {
    path: PathBuf,
    caption: String,
    range: Range<usize>,
    // An entry for each matching line. Keyboard navigation visits individual
    // matches, including multiple occurrences on the same line.
    rows: Vec<usize>,
    state: Expansion,
    top: f32,
}

impl FileMatches {
    fn count(&self) -> usize {
        if self.state.folded {
            0
        } else if self.state.all {
            self.rows.len()
        } else {
            self.rows.len().min(PREVIEW)
        }
    }
    fn header(&self) -> f32 {
        HEAD + if self.state.folded || self.caption.is_empty() {
            0.
        } else {
            STEP
        }
    }
    fn more(&self) -> bool {
        !self.state.folded && self.rows.len() > self.count()
    }
    fn height(&self) -> f32 {
        self.header() + GAP + (self.count() + usize::from(self.more())) as f32 * STEP
    }
    fn line_hits(&self, row: usize) -> Range<usize> {
        self.rows[row]..self.rows.get(row + 1).copied().unwrap_or(self.range.end)
    }
}

#[derive(Default)]
pub(super) struct Groups {
    files: Vec<FileMatches>,
    height: f32,
    current: Option<PathBuf>,
    generation: u64,
    matches: Vec<Range<usize>>,
}

impl Groups {
    pub(super) fn for_path(&self, file: Option<&Path>, generation: u64) -> bool {
        file.is_some() && file == self.current.as_deref() && generation == self.generation
    }
    pub(super) fn highlights(&self) -> &[Range<usize>] {
        &self.matches
    }

    fn rebuild(
        &mut self,
        entries: &[SideEntry],
        root: Option<&Path>,
        current: Option<&Path>,
        generation: u64,
    ) {
        let expanded: std::collections::HashMap<_, _> = self
            .files
            .drain(..)
            .filter(|f| f.state.folded || f.state.all)
            .map(|f| (f.path, f.state))
            .collect();
        self.current = current.map(Path::to_path_buf);
        self.generation = generation;
        self.matches.clear();
        for (i, entry) in entries.iter().enumerate() {
            let (Some(path), Some(hit)) = (&entry.path, &entry.mark) else {
                continue;
            };
            if self.files.last().is_none_or(|group| group.path != *path) {
                let caption = root
                    .and_then(|base| path.parent()?.strip_prefix(base).ok())
                    .filter(|dir| !dir.as_os_str().is_empty())
                    .map(|dir| format!("{} /", dir.to_string_lossy().replace('/', " / ")))
                    .unwrap_or_default();
                self.files.push(FileMatches {
                    path: path.clone(),
                    caption,
                    range: i..i,
                    rows: Vec::new(),
                    state: expanded.get(path).copied().unwrap_or_default(),
                    top: 0.,
                });
            }
            let file = self.files.last_mut().unwrap();
            file.range.end = i + 1;
            if file.rows.is_empty() || !hit.same_line {
                file.rows.push(i);
            }
            if Some(path.as_path()) == current {
                self.matches.push(entry.offset..hit.end);
            }
        }
        self.layout();
    }
    fn layout(&mut self) {
        self.height = 0.;
        for file in &mut self.files {
            file.top = self.height;
            self.height += file.height();
        }
    }
}

impl Sidebar {
    fn bound_results(&mut self) {
        self.max_scroll = (self.grouped.height - self.area.h).max(0.);
        self.scroll = self.scroll.clamp(0., self.max_scroll);
    }
    pub(super) fn reveal_result(&mut self, i: usize) {
        let group = self
            .grouped
            .files
            .partition_point(|file| file.range.end <= i);
        let Some(file) = self.grouped.files.get_mut(group) else {
            return;
        };
        if !file.range.contains(&i) {
            return;
        }
        let row = file
            .rows
            .partition_point(|first| *first <= i)
            .saturating_sub(1);
        let resize = file.state.folded || row >= file.count();
        file.state.folded = false;
        file.state.all |= row >= PREVIEW;
        let top = file.top + file.header() + row as f32 * STEP;
        let start = if row == 0 { file.top } else { top };
        self.scroll = self.scroll.min(start).max(top + STEP - self.area.h);
        if resize {
            self.grouped.layout();
        }
        self.bound_results();
    }
    pub(super) fn change_result(&mut self, index: usize, more: bool) {
        let Some(file) = self.grouped.files.get_mut(index) else {
            return;
        };
        if more {
            file.state.all = true;
            file.state.folded = false;
        } else {
            file.state.folded = !file.state.folded;
        }
        self.grouped.layout();
        self.bound_results();
    }
}

impl Editor {
    pub(super) fn accept_rows(&mut self, result: SideResults) {
        if self.side.kind == SideKind::Search {
            let old = self.side.index.and_then(|i| self.side.items.get(i));
            self.side.index = old.and_then(|entry| {
                result
                    .items
                    .iter()
                    .position(|row| row.path == entry.path && row.offset == entry.offset)
            });
            self.side.grouped.rebuild(
                &result.items,
                self.file.folder.as_deref(),
                self.file.path.as_deref(),
                self.doc.index.generation,
            );
            self.side.bound_results();
        } else if self.side.keyboard {
            // A scan may reorder rows between a key press and the next frame.
            // Keep the chosen path, and never open its replacement by accident.
            let old = self.side.index.and_then(|i| self.side.items.get(i));
            let path = old
                .and_then(|e| e.path.as_ref())
                .or(self.file.path.as_ref());
            self.side.index = path.and_then(|p| {
                result
                    .items
                    .iter()
                    .position(|entry| entry.path.as_ref() == Some(p))
            });
            if old.is_some() && self.side.index.is_none() {
                self.side.pending_keys.clear();
            }
        }
        self.side.previews.invalidate();
        self.side.items = result.items;
        self.side.incomplete = result.incomplete;
        self.side.index = self.side.index.filter(|i| *i < self.side.items.len());
    }

    pub(super) fn folder_results(&mut self, b: &mut Brush) {
        let t = self.theme.clone();
        let w = self.side.width;
        let h = self.screen.h;
        let ink = mix(t.aside, t.fg, 0.85);
        let dim = mix(t.aside, t.fg, 0.48);
        let rule = mix(t.aside, t.fg, 0.065);
        b.fill(Rect::new(0., 0., w, h), t.aside);
        b.fill(Rect::new(w - 1., 0., 1., h), mix(t.aside, t.fg, 0.1));
        let back = Rect::new(5., 24., 30., 28.);
        if self.hover == "side-clear" {
            b.round(back, 4., rule);
        }
        b.tool_glyph("side-clear", 20., 39., ink);
        self.hit(back, "side-clear");
        let flags = self.side.options;
        let edge = w - 17.;
        let split = edge - 66.;
        self.draw_field(
            b,
            SIDE,
            Rect::new(37., 26., split - 36., 24.),
            self.tr("Search", "搜索"),
        );
        b.fill(
            Rect::new(split, 49., edge - split, 1.),
            if self.field == Some(SIDE) {
                t.focus
            } else {
                t.rule
            },
        );
        for (idx, (id, label, on)) in [
            ("folder-case", "Aa", flags.case),
            ("folder-words", "W", flags.words),
            ("folder-regex", ".*", flags.regex),
        ]
        .into_iter()
        .enumerate()
        {
            let r = Rect::new(split + 22. * idx as f32, 27., 21., 21.);
            if on || self.hover == id {
                b.round(r, 4., mix(t.aside, t.focus, if on { 0.18 } else { 0.08 }));
            }
            let color = if on { t.focus } else { dim };
            b.label_with(r, label, if idx == 1 { 10. } else { 12. }, color, true, 1);
            if idx == 1 {
                b.fill(Rect::new(r.x + 3., r.bottom() - 4., 15., 1.), color);
                for x in [r.x + 3., r.right() - 4.] {
                    b.fill(Rect::new(x, r.y + 10., 1., 6.), color);
                }
            }
            self.hit(r, id);
        }
        let top = 60.;
        let foot = if self.side.incomplete { 28. } else { 0. };
        let area = Rect::new(0., top, w - 1., h - top - foot);
        self.side.area = area;
        self.side.bound_results();
        if self.file.folder.is_none() {
            self.text_button(
                b,
                Rect::new(16., top + 14., w - 32., 30.),
                "folder",
                self.tr("Open Folder…", "打开文件夹…"),
                false,
            );
        } else if self.side.items.is_empty() {
            let status = if flags.invalid {
                self.tr("Invalid regular expression", "正则表达式无效")
            } else if self.side.results.is_some() {
                self.tr("Searching…", "正在搜索…")
            } else if self.fields[SIDE].value().is_empty() {
                self.tr("Search across files", "搜索文件夹中的文档")
            } else {
                self.tr("No matches", "没有匹配结果")
            };
            b.center(Rect::new(8., top + 15., w - 16., 24.), status, 13., t.muted);
        }
        let hover = &self.hover;
        let selected = self.side.index.unwrap_or(0);
        let scroll = self.side.scroll;
        let items = &self.side.items;
        let groups = &self.side.grouped.files;
        let face = gpui::font("Avenir Next");
        let mut title_face = gpui::font("Open Sans");
        title_face.weight = gpui::FontWeight::BOLD;
        b.clip(area, |b| {
            let first = groups.partition_point(|file| file.top + file.height() <= scroll);
            let hit = |id: String, r: Rect| Hit {
                id,
                r: Rect::new(
                    r.x,
                    r.y.max(top),
                    r.w,
                    r.bottom().min(area.bottom()) - r.y.max(top),
                ),
            };
            for (i, file) in groups.iter().enumerate().skip(first) {
                let y = top + file.top - scroll;
                if y >= area.bottom() {
                    break;
                }
                let Some(first) = items.get(file.range.start) else {
                    break;
                };
                if i > 0 {
                    b.fill(Rect::new(0., y, w - 1., 0.5), rule);
                }
                if y + file.header() >= top {
                    let id = format!("match-fold:{i}");
                    let header = Rect::new(0., y, w - 1., file.header());
                    if *hover == id {
                        b.fill(header, rule);
                    }
                    self.hits.push(hit(id, header));
                    b.disclosure(16., y + 17., dim, !file.state.folded);
                    let count = file.range.len().to_string();
                    let badge_width = 15. + (count.len() - 1) as f32 * 7.;
                    let badge = Rect::new(w - 7. - badge_width, y + 5.5, badge_width, 20.);
                    b.round(badge, 2., rule);
                    b.center(badge, &count, 13., ink);
                    let name = first.text.as_str();
                    let (stem, extension) = name
                        .rfind('.')
                        .filter(|v| *v != 0)
                        .map_or((name, ""), |at| name.split_at(at));
                    let title = Rect::new(24., y + 0.5, badge.x - 27., HEAD);
                    let width = f32::from(b.line(stem, title_face.clone(), 14., t.fg).width());
                    b.label_face(title, stem, 14., t.fg, title_face.clone(), 0);
                    if width + 7. < title.w {
                        b.label_face(
                            Rect::new(24. + width, title.y, title.w - width, HEAD),
                            extension,
                            14.,
                            mix(t.aside, t.fg, 0.24),
                            face.clone(),
                            0,
                        );
                    }
                    if !file.state.folded && !file.caption.is_empty() {
                        b.label_face(
                            Rect::new(24., y + HEAD - 3., w - 32., STEP),
                            &file.caption,
                            12.,
                            dim,
                            gpui::font("Menlo"),
                            0,
                        );
                    }
                }
                let base = y + file.header();
                let start = ((top - base) / STEP).floor().max(0.) as usize;
                for row in start..file.count() {
                    let y = base + row as f32 * STEP;
                    if y >= area.bottom() {
                        break;
                    }
                    let range = file.line_hits(row);
                    let active = range.contains(&selected);
                    let idx = if active { selected } else { range.start };
                    let Some(item) = items.get(idx) else {
                        break;
                    };
                    let Some(mark) = &item.mark else {
                        continue;
                    };
                    let id = format!("side:{idx}");
                    let rect = Rect::new(0., y, w - 1., STEP);
                    if active || *hover == id {
                        b.fill(rect, rule);
                    }
                    self.hits.push(hit(id, rect));
                    let line = b.line(&item.detail, face.clone(), 13., ink);
                    let source_start = item.offset - mark.span.start;
                    let left = f32::from(line.x_for_index(mark.span.start));
                    let right = f32::from(line.x_for_index(mark.span.end));
                    let x = 24. - (right - w + 56.).max(0.).min(left);
                    let clip = Rect::new(24., y, w - 31., STEP);
                    b.clip(clip, |b| {
                        let first_match = range.start;
                        let Some(raw) = items.get(range) else {
                            return;
                        };
                        let begin = raw.partition_point(|entry| {
                            entry.mark.as_ref().is_none_or(|m| m.end <= source_start)
                        });
                        for (j, entry) in raw.iter().enumerate().skip(begin) {
                            if entry.offset >= source_start + item.detail.len() {
                                break;
                            }
                            let Some(m) = &entry.mark else {
                                continue;
                            };
                            let p = entry.offset.saturating_sub(source_start);
                            let q = (m.end - source_start).min(item.detail.len());
                            let l = x + f32::from(line.x_for_index(p));
                            let r = x + f32::from(line.x_for_index(q));
                            if r > clip.x && l < clip.right() && first_match + j != idx {
                                let start = l.max(clip.x);
                                self.hits.push(hit(
                                    format!("side:{}", first_match + j),
                                    Rect::new(start, y, r.min(clip.right()) - start, STEP),
                                ));
                            }
                            b.fill(
                                Rect::new(l, y + 2., (r - l).max(1.), STEP - 5.),
                                if t.dark { 0x78603a } else { 0xffead2 },
                            );
                        }
                        b.draw(&line, x, y + 0.5, STEP);
                    });
                }
                if file.more() {
                    let id = format!("match-more:{i}");
                    let row = Rect::new(0., base + file.count() as f32 * STEP, w - 1., STEP);
                    if !row.intersects(area) {
                        continue;
                    }
                    let count = file.rows.len() - file.count();
                    let more = if self.prefs.zh() {
                        format!("显示其余 {count} 行")
                    } else if count == 1 {
                        "show 1 more match".into()
                    } else {
                        format!("show {count} more matches")
                    };
                    b.label_face(
                        Rect::new(24., row.y + 0.5, w - 32., STEP),
                        &more,
                        13.,
                        if *hover == id { t.focus } else { ink },
                        face.clone(),
                        0,
                    );
                    self.hits.push(hit(id, row));
                }
            }
        });
        if self.side.incomplete {
            b.center(
                Rect::new(5., h - foot, w - 10., foot),
                self.tr("Some files or results omitted", "有文件或结果未显示"),
                12.,
                t.muted,
            );
        }
        if self.side.max_scroll > 0. && area.contains(self.mouse.0, self.mouse.1) {
            let thumb = (area.h * area.h / self.side.grouped.height)
                .max(18.)
                .min(area.h);
            b.round(
                Rect::new(
                    w - 6.,
                    top + (area.h - thumb) * scroll / self.side.max_scroll,
                    4.,
                    thumb,
                ),
                2.,
                mix(t.fg, t.aside, 0.66),
            );
        }
        self.hit(Rect::new(w - 3., 0., 6., h), "divider");
    }
}
