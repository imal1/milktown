//! One immutable source for both pages. The writing document, its selection
//! and its viewport stay in the editor while file monitoring continues.
use super::*;
use crate::layout::MarkdownPair;

#[derive(Default)]
pub struct PlainPane {
    pub page: Page,
    pub area: Rect,
    media: Media,
    scroll_x: f32,
    offset: (f32, f32),
}

impl PlainPane {
    /// Convert a page rectangle to its painted position in the window.
    pub fn screen(&self, rect: Rect) -> Rect {
        rect.slide(self.offset.0, self.offset.1)
    }
}

#[derive(Clone, Copy)]
enum ReadingPoint {
    Text(usize),
    PreviewBlock(usize),
}

pub(super) struct Comparison {
    doc: Document,
    path: Option<PathBuf>,
    rendered: PlainPane,
    source: PlainPane,
    pairs: Vec<MarkdownPair>,
    pointer: Option<(f32, f32)>,
    selection: Selection,
    scroll: f32,
    reading: Option<(ReadingPoint, f32)>,
    reading_source: bool,
}

impl Editor {
    /// The visible preview and Markdown pages with their window-space bounds.
    pub fn plain_pages(&self) -> Option<(&PlainPane, &PlainPane)> {
        self.plain_compare
            .as_ref()
            .map(|view| (&view.rendered, &view.source))
    }

    pub(super) fn comparing(&self) -> bool {
        self.plain_compare.is_some() && self.overlay.dialog.is_none()
    }

    pub(super) fn plain_command_enabled(&self, id: &str) -> bool {
        if id == "copy" {
            return self
                .plain_compare
                .as_ref()
                .is_some_and(|view| !view.selection.empty());
        }
        matches!(
            id,
            "plain-compare"
                | "source"
                | "escape"
                | "close"
                | "new"
                | "new-tab"
                | "new-window"
                | "fullscreen"
                | "zoom-in"
                | "zoom-out"
                | "actual"
        ) || menus::APP
            .iter()
            .chain(menus::WINDOW)
            .chain(menus::HELP)
            .any(|item| item.id == id)
    }

    pub(super) fn open_plain_compare(&mut self, from_source: bool) {
        self.doc.unmark();
        self.stop_quick();
        self.field = None;
        self.drag = None;
        self.side.keyboard = false;
        self.side.pending_keys.clear();
        self.overlay.stats = false;
        self.hover.clear();
        self.tooltip = None;
        self.tip_pending = false;
        let mut pos = self.doc.cursor();
        let dy = self.view.y - self.scroll;
        let caret = self.page.caret(pos).slide(self.view.x - self.scroll_x, dy);
        if !caret.intersects(self.view) {
            pos = self.page.hit(self.scroll_x, self.scroll + 5.);
        }
        let y = self.page.caret(pos).y + dy;
        let mut rendered = PlainPane::default();
        rendered.media.snapshot_images(&self.media);
        self.plain_compare = Some(Box::new(Comparison {
            doc: self.doc.read_only_snapshot(),
            path: self.file.path.clone(),
            rendered,
            source: PlainPane::default(),
            pairs: Vec::new(),
            pointer: None,
            selection: Selection::default(),
            scroll: 0.,
            reading: Some((ReadingPoint::Text(pos), y)),
            reading_source: from_source,
        }));
    }

    pub(super) fn close_plain_for_source(&mut self, w: &mut Window) -> Option<Selection> {
        let selection = self.plain_compare.as_ref()?.selection;
        (self.close_plain_compare(w) && !selection.empty()).then_some(selection)
    }

    /// Return true only when a position from the comparison is still valid.
    pub(super) fn close_plain_compare(&mut self, w: &mut Window) -> bool {
        self.plain_compare.take().is_some_and(|mut view| {
            for pane in [&mut view.rendered, &mut view.source] {
                pane.media.clear();
                pane.media.tick(w);
            }
            self.reset_blink();
            // A reload rebuilds the index even when the source is identical.
            let current = view.doc.index.generation == self.doc.index.generation
                || (view.path == self.file.path && view.doc.snapshot() == self.doc.snapshot());
            self.media.resuming_writer = current;
            if !current {
                self.notify(self.tr(
                    "Document changed. Editing position updated.",
                    "文稿已更改，编辑位置已更新。",
                ));
            }
            current
        })
    }
}

impl Comparison {
    pub(super) fn tick(&mut self, w: &mut Window) -> bool {
        // Always poll both queues, including syntax highlighting on the source side.
        self.rendered.media.tick(w) | self.source.media.tick(w)
    }

    pub(super) fn contains(&self, x: f32, y: f32) -> bool {
        self.rendered.area.contains(x, y) || self.source.area.contains(x, y)
    }

    pub(super) fn text_at(&self, x: f32, y: f32) -> Option<usize> {
        // The panes share a viewport when stacked. Only painted text has
        // an insertion point, never the nearest row across alignment space.
        [(&self.rendered, true), (&self.source, false)]
            .into_iter()
            .filter(|(pane, _)| pane.area.contains(x, y))
            .find_map(|(pane, preview)| {
                let row = pane.page.rows.iter().find(|row| {
                    let rect = pane.screen(row.rect);
                    (rect.y..rect.bottom()).contains(&y)
                        && (rect.x..rect.right()).contains(&x)
                        && !row.projection.text.is_empty()
                })?;
                // A failed image shows a generated path and message. Even
                // equal byte lengths do not imply matching grapheme stops.
                if preview
                    && matches!(self.doc.index.lines[row.logical].kind, Kind::Image(_))
                    && row
                        .projection
                        .spans
                        .iter()
                        .any(|s| s.flags & markdown::SYNTAX != 0)
                {
                    return Some(row.base);
                }
                Some(row.offset(x - pane.offset.0))
            })
            .map(|p| self.editing_position(p))
    }

    fn editing_position(&self, p: usize) -> usize {
        let lines = &self.doc.index.lines;
        let n = self.doc.line(p);
        let line = &lines[n];
        let target = match line.kind {
            // The writer reveals the full image source on focus. A path
            // must not snap to the caption while the bitmap is loading.
            Kind::Image(_) => return p,
            Kind::Setext | Kind::FenceEnd | Kind::MathEnd => lines[n - 1].end(),
            Kind::FenceStart(_) | Kind::MathStart => lines
                .get(n + 1)
                .filter(|next| matches!(next.kind, Kind::Code(_) | Kind::Math))
                .map_or(line.end(), |next| next.start),
            Kind::Delimiter => {
                // Keep the column even though the rule has no row in rich text.
                // Prefer the first body row, falling back to the matching header.
                let column = line
                    .cell_ranges
                    .partition_point(|r| r.end < p - line.start)
                    .min(line.cell_ranges.len() - 1);
                if let Some(body) = lines.get(n + 1)
                    && let Some(cell) = body.cell_ranges.get(column)
                {
                    body.start + cell.start
                } else {
                    let header = &lines[n - 1];
                    header.start + header.cell_ranges[column].end
                }
            }
            _ => self.rendered.page.content_position(&self.doc, p),
        };
        // Hidden inline delimiters leave gaps between the visible source
        // spans. Stay in this row (and cell), even next to a rowless image.
        if let Some(row) = self.rendered.page.row_at(target)
            && row.range().start <= target
            && target <= row.range().end
        {
            let local = target - row.base;
            if let Some(pos) = row
                .projection
                .spans
                .iter()
                .map(|s| local.clamp(s.src.start, s.src.end))
                .min_by_key(|pos| pos.abs_diff(local))
            {
                return row.base + pos;
            }
        }
        target
    }

    pub(super) fn select_source(&mut self, x: f32, y: f32, extend: bool) -> bool {
        let pane = &self.source;
        // Drag scrolling may have advanced since the last paint.
        let x = x - pane.offset.0;
        let y = (y - pane.area.y).clamp(0., pane.area.h.max(0.)) + self.scroll;
        // Unlike Page::hit, never start a selection in alignment space.
        let rows = &pane.page.rows;
        let i = rows.partition_point(|row| row.rect.bottom() <= y);
        let Some(row) = rows.get(i).filter(|row| row.rect.y <= y) else {
            // A drag across padding ends at the block boundary, including
            // its actual line ending. The padding has no columns of its own.
            if extend {
                self.selection.head = rows.get(i).map_or(self.doc.len(), |row| row.range().start);
            }
            return extend;
        };
        if !extend && x < pane.page.first_x - 10. {
            return false;
        }
        let pos = row.offset(x);
        if extend {
            self.selection.head = pos;
        } else {
            self.selection = Selection::caret(pos);
        }
        true
    }

    pub(super) fn copy(&self) {
        if !self.selection.empty() {
            mac::clipboard(&self.doc.slice(self.selection.range()), None);
        }
    }

    fn clamp_scroll(&mut self) {
        let height = self.rendered.page.height.max(self.source.page.height);
        self.scroll = self
            .scroll
            .clamp(0., (height - self.rendered.area.h).max(0.));
        let pane = &mut self.rendered;
        pane.scroll_x = pane
            .scroll_x
            .clamp(0., (pane.page.wide - pane.area.w).max(0.));
    }

    fn scroll_by(&mut self, delta: f32, source: bool) -> bool {
        let old = self.scroll;
        self.scroll += delta;
        self.clamp_scroll();
        if self.scroll != old {
            self.reading = None;
            self.reading_source = source;
        }
        self.scroll != old
    }

    pub(super) fn scroll_selection(
        &mut self,
        pointer: Point<Pixels>,
        vertical: impl FnOnce(f32, Rect) -> f32,
    ) -> bool {
        let y = pointer.y.into();
        let scrolled = self.scroll_by(vertical(y, self.source.area), true);
        // The pointer can leave the window even when the page already fits.
        let previous = self.selection.head;
        self.select_source(pointer.x.into(), y, true);
        scrolled || self.selection.head != previous
    }

    fn stacked(&self) -> bool {
        self.rendered.area == self.source.area
    }

    fn preview_block(pairs: &[MarkdownPair], y: f32) -> Option<usize> {
        let i = pairs.partition_point(|p| p.rendered.end <= y);
        pairs.get(i)?.rendered.contains(&y).then_some(i)
    }

    fn hovered(&self) -> Option<usize> {
        let (x, y) = self.pointer?;
        let page_y = y - self.rendered.area.y + self.scroll;
        if self.rendered.area.contains(x, y)
            && let Some(i) = Self::preview_block(&self.pairs, page_y)
        {
            return Some(i);
        }
        if self.source.area.contains(x, y) {
            let i = self.pairs.partition_point(|p| p.source.end <= page_y);
            return self.pairs.get(i)?.source.contains(&page_y).then_some(i);
        }
        None
    }

    pub(super) fn hover(&mut self, pointer: Option<(f32, f32)>) -> bool {
        let old = self.hovered();
        self.pointer = pointer;
        old != self.hovered()
    }

    pub(super) fn wheel(&mut self, x: f32, y: f32, dx: f32, dy: f32) {
        // Momentum events can continue after the pointer has left the window.
        if self.pointer.is_some() {
            self.pointer = Some((x, y));
        }
        if self.contains(x, y) {
            let (preview, source) = if self.stacked() {
                let preview =
                    Self::preview_block(&self.pairs, y - self.rendered.offset.1).is_some();
                (preview, !preview)
            } else {
                (
                    self.rendered.area.contains(x, y),
                    self.source.area.contains(x, y),
                )
            };
            if preview {
                self.rendered.scroll_x -= dx;
            }
            self.scroll_by(-dy, source);
        }
    }

    pub(super) fn draw(
        &mut self,
        b: &mut Brush,
        screen: Rect,
        theme: &Theme,
        prefs: &Prefs,
        zoom: f32,
    ) {
        let mut prefs = prefs.clone();
        prefs.set("online", false);
        let mid = (screen.w * 0.5).floor();
        let bar = 30.;
        let h = screen.h - bar;
        // Use the same breakpoint as version comparison. The panes can
        // keep the same individual width when switching between layouts.
        let stacked = screen.w < 795.;
        let was_stacked = self.stacked();
        if stacked {
            self.rendered.area = Rect::new(0., bar, screen.w, h);
            self.source.area = self.rendered.area;
        } else {
            self.rendered.area = Rect::new(0., bar, mid, h);
            self.source.area = Rect::new(mid, bar, screen.w - mid, h);
        }
        let mut preview = Typesetter {
            window: b.w,
            doc: &self.doc,
            theme,
            prefs: &prefs,
            mode: Modes {
                zoom,
                ..Modes::default()
            },
            media: &mut self.rendered.media,
            path: self.path.as_deref(),
        };
        let mut markdown = Typesetter {
            mode: Modes {
                source: true,
                ..preview.mode
            },
            media: &mut self.source.media,
            ..preview
        };
        // Position only fresh pages, even when a resize changes just one width.
        if stacked != was_stacked
            || !self
                .rendered
                .page
                .matches_markdown(&preview, self.rendered.area.w)
            || !self
                .source
                .page
                .matches_markdown(&markdown, self.source.area.w)
        {
            // Capture once after scrolling. Re-sampling a new wrap on each
            // resize would gradually drift away from the original character.
            let (pos, y) = *self.reading.get_or_insert_with(|| {
                // Prefer the pane scrolled by the reader, unless the other
                // pane has content where this one has alignment space.
                let top = self.scroll + 5.;
                let at_top = |page: &Page, x: f32| {
                    let pos = page.hit(x, top);
                    let rect = page.caret(pos);
                    let gap = (rect.y - top).max(top - rect.bottom()).max(0.);
                    (gap, (ReadingPoint::Text(pos), bar + rect.y - self.scroll))
                };
                let (left_gap, left) = at_top(&self.rendered.page, self.rendered.scroll_x);
                // An image or empty fence can have no text to hit. Its
                // top-level block is stable within the immutable snapshot.
                if left_gap > 0.
                    && (was_stacked || !self.reading_source)
                    && let Some(i) = Self::preview_block(&self.pairs, top)
                {
                    let y = bar + self.pairs[i].rendered.start - self.scroll;
                    return (ReadingPoint::PreviewBlock(i), y);
                }
                let (right_gap, right) = at_top(&self.source.page, 0.);
                if left_gap != right_gap {
                    self.reading_source = right_gap < left_gap;
                }
                if self.reading_source { right } else { left }
            });
            self.rendered.page = preview.build_markdown(self.rendered.area.w);
            self.source.page = markdown.build_markdown(self.source.area.w);
            self.pairs =
                self.rendered
                    .page
                    .align_markdown(&mut self.source.page, &self.doc.index, stacked);
            let pane = if self.reading_source {
                &self.source
            } else {
                &self.rendered
            };
            let page_y = match pos {
                ReadingPoint::Text(byte) => {
                    let line = self.doc.line(byte);
                    let kind = &self.doc.index.lines[line].kind;
                    let hidden = !self.reading_source
                        && pane.page.row_at(byte).is_none_or(|row| row.logical != line);
                    // A bitmap can replace many lines of code. A preview
                    // caret could land in another paragraph, so follow
                    // the exact line or hidden delimiter in Markdown.
                    if hidden
                        && (kind.code()
                            || matches!(kind, Kind::MathStart | Kind::Math | Kind::MathEnd))
                    {
                        self.reading_source = true;
                        self.source.page.caret(byte).y
                    } else if hidden && matches!(kind, Kind::Image(_) | Kind::MathSingle) {
                        pane.page.positions[line]
                    } else {
                        pane.page.caret(byte).y
                    }
                }
                ReadingPoint::PreviewBlock(i) => self.pairs[i].rendered.start,
            };
            self.scroll = pane.area.y + page_y - y;
        }
        self.clamp_scroll();
        if let Some(i) = self.hovered() {
            let pair = &self.pairs[i];
            let tint = mix(theme.bg, theme.select, 0.24);
            for (area, rows) in [
                (self.rendered.area, &pair.rendered),
                (self.source.area, &pair.source),
            ] {
                let y = area.y + rows.start - self.scroll;
                b.clip(area, |b| {
                    b.fill(Rect::new(area.x, y, area.w, rows.end - rows.start), tint);
                });
            }
        }
        let gutter = self.source.page.first_x - 10.;
        if stacked {
            b.center(
                Rect::new(0., 0., screen.w, bar),
                prefs.tr("Preview / Markdown", "排版 / 原文"),
                13.,
                theme.fg,
            );
            // Restrict the gutter to the visible Markdown parts of each pair.
            let start = self.pairs.partition_point(|p| p.source.end <= self.scroll);
            b.clip(self.source.area, |b| {
                for pair in &self.pairs[start..] {
                    let rows = &pair.source;
                    if rows.start >= self.scroll + h {
                        break;
                    }
                    let y = bar + rows.start - self.scroll;
                    b.fill(Rect::new(0., y, gutter, rows.end - rows.start), theme.block);
                }
            });
        } else {
            b.fill(Rect::new(mid, bar, gutter, h), theme.block);
        }
        for (pane, title, selection) in [
            (&mut self.rendered, prefs.tr("Preview", "排版"), 0..0),
            (
                &mut self.source,
                prefs.tr("Markdown", "原文"),
                self.selection.range(),
            ),
        ] {
            let area = pane.area;
            if !stacked {
                b.center(Rect::new(area.x, 0., area.w, bar), title, 13., theme.fg);
            }
            pane.offset = (area.x - pane.scroll_x, area.y - self.scroll);
            pane.page.paint_with_selection(
                b,
                &self.doc,
                theme,
                PaintOptions {
                    area,
                    offset: pane.offset,
                    is_focused: !selection.is_empty(),
                    blink: false,
                    matches: &[],
                    spelling: &[],
                    field: false,
                },
                selection,
            );
        }
        let border = mix(theme.bg, theme.fg, 0.15);
        b.fill(Rect::new(0., bar - 1., screen.w, 1.), border);
        if !stacked {
            b.fill(Rect::new(mid, bar, 1., h), border);
        }
    }
}
