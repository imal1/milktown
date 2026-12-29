use super::*;
use unicode_segmentation::UnicodeSegmentation;
impl Editor {
    pub(super) fn hit(&mut self, r: Rect, id: &str) {
        self.hits.push(Hit { r, id: id.into() })
    }
    pub(super) fn button(&mut self, b: &mut Brush, r: Rect, id: &str, icon: &str, toggle: bool) {
        let t = &self.theme;
        if self.hover == id || toggle {
            b.round(r, 5., mix(t.bg, t.fg, if toggle { 0.14 } else { 0.075 }))
        }
        b.icon(
            r,
            icon,
            15.,
            if toggle {
                t.accent
            } else {
                mix(t.fg, t.bg, 0.18)
            },
        );
        self.hit(r, id);
    }
    pub(super) fn text_button(&mut self, b: &mut Brush, r: Rect, id: &str, s: &str, primary: bool) {
        let t = &self.theme;
        let bg = if primary { t.focus } else { t.panel };
        let fg = if primary { 0xffffff } else { t.fg };
        b.stroke(
            r,
            6.,
            if self.hover == id {
                mix(bg, fg, 0.085)
            } else {
                bg
            },
            if primary {
                t.focus
            } else {
                mix(t.panel, t.fg, 0.18)
            },
            0.8,
        );
        b.center(r, s, 13., fg);
        self.hit(r, id)
    }
    /// Message currently shown at the bottom of the window.
    pub fn visible_notice(&self) -> Option<&str> {
        self.notice.as_ref().map(|(text, _)| text.as_str())
    }
    pub(super) fn draw(&mut self, screen: Rect, b: &mut Brush) {
        self.screen = screen;
        self.hits.clear();
        b.fill(screen, self.theme.bg);
        let focused = self.focus.is_focused(b.w) || self.test;
        if self.settings {
            self.settings_ui(b);
        } else if let Some(compare) = self.plain_compare.as_mut() {
            compare.draw(b, screen, &self.theme, &self.prefs, self.modes.zoom);
        } else {
            if self.side.open {
                self.side.width = self
                    .side
                    .wanted_width
                    .min(screen.w * 0.62)
                    .min((screen.w - 238.).max(142.))
            }
            let left = if self.side.open { self.side.width } else { 0. };
            let bar = if b.w.is_fullscreen() { 25. } else { 30. };
            let start = bar
                + if self.search.visible {
                    if screen.w - left >= 431. {
                        if self.search.replace { 61. } else { 30. }
                    } else if self.search.replace {
                        78.
                    } else {
                        41.
                    }
                } else {
                    0.
                };
            let status = if self.prefs.on("statusbar") { 25. } else { 0. };
            let height = screen.h - start - status;
            let inspector = if self.inspector.visible {
                (height * 0.54).min(159.)
            } else {
                0.
            };
            self.view = Rect::new(left, start, screen.w - left, height - inspector);
            self.ensure_page(b.w);
            if self.modes.source {
                b.fill(Rect::new(left, start, 47., self.view.h), self.theme.block)
            }
            let (dx, dy) = (left - self.scroll_x, start - self.scroll);
            self.page.paint(
                b,
                &self.doc,
                &self.theme,
                PaintOptions {
                    area: self.view,
                    offset: (dx, dy),
                    is_focused: focused
                        && self.field.is_none()
                        && !self.side.keyboard
                        && self.overlay.dialog.is_none(),
                    blink: self.blink || self.doc.marked.is_some(),
                    matches: if self.side.open
                        && self.side.kind == SideKind::Search
                        && !self.search.visible
                        && !self.side.refresh
                        && self
                            .side
                            .grouped
                            .for_path(self.file.path.as_deref(), self.doc.index.generation)
                    {
                        self.side.grouped.highlights()
                    } else {
                        &self.search.matches
                    },
                    spelling: self
                        .spelling
                        .ranges(&self.doc, self.prefs.on("spell") && !self.modes.source),
                    field: false,
                },
            );
            for art in &self.page.art {
                if let Some(id) = &art.action {
                    let mut r = art.rect.slide(dx, dy);
                    if id == "code-gutter" {
                        r.w += 7.;
                    }
                    if r.intersects(self.view) {
                        self.hits.push(Hit { r, id: id.clone() })
                    }
                }
            }
            if self.drag.as_deref() == Some("drag-text")
                && self.view.contains(self.mouse.0, self.mouse.1)
            {
                let target = self.mouse_offset(self.mouse.0, self.mouse.1);
                let selected = self.doc.sel.range();
                if !(selected.start..=selected.end).contains(&target) {
                    let r = self.page.caret(target).slide(dx, dy);
                    b.round(Rect::new(r.x, r.y, 2., r.h), 1., self.theme.focus)
                }
            }
            self.player_ui(b, dx, dy);
            if status > 0. {
                self.statusbar(b)
            }
            if self.side.open {
                self.sidebar_ui(b)
            }
            self.titlebar(b, left, bar);
            if self.search.visible {
                self.search_bar(b, left, bar)
            } else if self.pending_syntax.visible() {
                self.syntax_notice(b, left, bar)
            }
            if self.page.height > self.view.h
                && let Some(opacity) = self.scrollbar_opacity(screen.w)
            {
                let h = (self.view.h * self.view.h / self.page.height).max(28.);
                let y = self.view.y
                    + (self.view.h - h) * self.scroll.max(0.) / self.scroll_max().max(1.);
                let r = Rect::new(screen.w - 9., y, 6., h);
                b.round(r, 3., mix(self.theme.bg, self.theme.fg, 0.33 * opacity));
                self.hit(r.inset(-3.), "vscroll")
            }
            if inspector > 0. {
                self.inspector_ui(
                    b,
                    Rect::new(self.view.x, self.view.bottom(), self.view.w, inspector),
                );
            }
            if self.prefs.on("toolbar") && !self.doc.readonly && !self.modes.source {
                self.toolbar(b)
            }
            if !self.modes.source && !self.doc.readonly {
                self.table_bar(b)
            }
            if self.field.is_none()
                && !self.doc.readonly
                && !self.modes.source
                && self.doc.sel.empty()
                && !self.overlay.quick
                && self.overlay.dialog.is_none()
            {
                self.inline_math(b, dx, dy)
            }
            if self.field == Some(LANGUAGE) {
                self.language_ui(b)
            }
            if self.overlay.stats {
                self.stats_panel(b)
            }
            if self.overlay.quick {
                self.quick_ui(b)
            }
        }
        if self.overlay.dialog.is_some() {
            self.dialog_ui(b)
        }
        if self.overlay.popup.is_some() {
            self.popup_ui(b)
        }
        if let Some(text) = &self.tooltip {
            let t = &self.theme;
            let line = b.line(text, gpui::font(".SystemUIFont"), 12., t.fg);
            let width = (f32::from(line.width()) + 17.)
                .min(464.)
                .min(screen.w - 14.);
            let x = (self.mouse.0 - 8.).max(7.).min(screen.w - width - 7.);
            let y = if self.mouse.1 + 51. < screen.h {
                self.mouse.1 + 20.
            } else {
                self.mouse.1 - 34.
            };
            let r = Rect::new(x, y, width, 26.);
            b.shadow(r, 6., 57);
            b.stroke(
                r,
                6.,
                mix(t.panel, t.fg, 0.025),
                mix(t.panel, t.fg, 0.22),
                0.6,
            );
            b.label(Rect::new(x + 8., y, width - 16., r.h), text, 12., t.fg)
        }
        if let Some(text) = self.visible_notice() {
            let width =
                (text.chars().count() as f32 * 11. + 35.).clamp(150., (screen.w - 32.).max(150.));
            let r = Rect::new((screen.w - width) / 2., screen.h - 98., width, 33.);
            b.shadow(r, 8., 32);
            b.round(r, 8., if self.theme.dark { 0xe2e3e6 } else { 0x323337 });
            b.center(
                r.inset(3.),
                text,
                13.,
                if self.theme.dark { 0x232323 } else { 0xffffff },
            );
        }
    }
    fn update_stats(&mut self) {
        let d = &self.doc;
        let key = (
            d.index.generation,
            if d.sel.empty() { 0 } else { d.sel.anchor },
            if d.sel.empty() { 0 } else { d.sel.head },
        );
        if self.stats_version == key {
            return;
        }
        self.stats_version = key;
        (self.stats.total, self.stats.selection) =
            self.stats.counter.count(d, self.prefs.features());
        self.stats.read = self
            .stats
            .total
            .words
            .div_ceil(self.prefs.number("speed").max(1));
    }
    fn statistic(&self, unit: &str, selected: bool) -> (usize, &'static str) {
        let counts = if selected {
            self.stats.selection.unwrap_or(self.stats.total)
        } else {
            self.stats.total
        };
        let (v, en, zh) = match unit {
            "Characters" => (counts.chars, "Characters", "字符"),
            "Lines" if !selected => (self.doc.lines(), "Lines", "行"),
            "Minutes" if !selected => (self.stats.read, "Minutes", "分钟"),
            _ => (counts.words, "Words", "词"),
        };
        (
            v,
            self.tr(if v == 1 { en.trim_end_matches('s') } else { en }, zh),
        )
    }
    fn stat_label(&self, unit: &str) -> String {
        let (v, name) = self.statistic(
            unit,
            self.stats.selection.is_some() && !matches!(self.field, Some(FIND | REPLACE)),
        );
        format!("{v} {name}")
    }
    pub(super) fn scrollbar_opacity(&self, width: f32) -> Option<f32> {
        if self.mouse.0 > width - 25. {
            return Some(1.);
        }
        self.last_scroll
            .map(|when| ((0.88 - when.elapsed().as_secs_f32()) / 0.21).clamp(0., 1.))
    }
    fn titlebar(&mut self, b: &mut Brush, left: f32, h: f32) {
        let t = self.theme.clone();
        let w = self.screen.w;
        let r = Rect::new(left, 0., w - left, h);
        b.fill(r, t.bg);
        self.hit(r, "title");
        let title = self.title();
        let edited = self.doc.dirty();
        let suffix = if self.doc.readonly {
            self.tr(" — Read Only", " — 只读")
        } else if edited {
            self.tr(" — Edited", " — 已编辑")
        } else {
            ""
        };
        let show = self.mouse.1 >= 0. && self.mouse.1 <= h + 3.
            || self.prefs.on("wordCount")
            || self.overlay.stats;
        let count = if show {
            self.update_stats();
            self.stat_label(self.prefs.get("unit"))
        } else {
            String::new()
        };
        let limits = if left == 0. { 82. } else { 10. };
        let right = if show {
            if w - left > 650. { 188. } else { 56. }
        } else {
            10.
        };
        let max = (r.w - right - limits).max(40.);
        let center = w / 2.;
        let suffix_width = if suffix.is_empty() {
            0.
        } else {
            f32::from(
                b.line(suffix, gpui::font(".SystemUIFont"), 13., t.muted)
                    .width(),
            )
        };
        let text_width = f32::from(
            b.line(&title, gpui::font(".SystemUIFont").bold(), 13., t.fg)
                .width(),
        ) + 1.;
        let sym = if self.file.path.is_some() { 19. } else { 0. };
        let total = (text_width + suffix_width + sym).min(max);
        let x = (center - total / 2.)
            .min(w - right - total)
            .max(left + limits);
        if sym > 0. {
            b.icon(Rect::new(x, 0., 15., h), "doc.text", 15., t.muted);
            self.hit(Rect::new(x - 2., 4., 18., h - 8.), "reveal")
        }
        b.label_face(
            Rect::new(x + sym, 0., total - suffix_width - sym, h),
            &title,
            13.,
            mix(t.fg, t.bg, 0.17),
            gpui::font(crate::paint::SYSTEM).bold(),
            0,
        );
        if !suffix.is_empty() {
            b.label(
                Rect::new(x + total - suffix_width, 0., suffix_width + 3., h),
                suffix,
                13.,
                t.muted,
            )
        }
        if show {
            if sym > 0. && x + total + 18. < w - right {
                self.button(
                    b,
                    Rect::new(x + total, (h - 18.) / 2., 18., 18.),
                    "title-options",
                    "chevron.down",
                    false,
                );
            }
            if r.w > 650. {
                let stats = Rect::new(w - 185., (h - 24.) / 2., 132., 24.);
                b.label_with(
                    Rect::new(stats.x, stats.y, 110., 24.),
                    &count,
                    12.,
                    t.muted,
                    false,
                    2,
                );
                b.icon(
                    Rect::new(w - 68., stats.y, 13., 24.),
                    "chevron.up.chevron.down",
                    12.,
                    mix(t.fg, t.bg, 0.2),
                );
                self.hit(stats, "statistics")
            }
            for (id, dx, active) in [
                (
                    "outline-popover",
                    35.,
                    self.side.open && self.side.kind == SideKind::Outline,
                ),
                ("sidebar", 15., self.side.open),
            ] {
                let x = w - dx;
                let y = h / 2.;
                let rect = Rect::new(x - 10., y - 11., 20., 22.);
                let color = if active {
                    t.accent
                } else {
                    mix(t.fg, t.bg, 0.38)
                };
                if self.hover == id || active {
                    b.round(rect, 5., mix(t.bg, t.fg, if active { 0.14 } else { 0.075 }));
                }
                if id == "outline-popover" {
                    for dy in [-5., -1., 3.] {
                        b.fill(Rect::new(x - 6., y + dy, 2., 2.), color);
                        b.fill(Rect::new(x - 2., y + dy, 9., 2.), color)
                    }
                } else {
                    b.fill(Rect::new(x - 5., y - 6., 12., 1.5), color);
                    b.fill(Rect::new(x - 5., y + 4.5, 12., 1.5), color);
                    b.fill(Rect::new(x - 5., y - 4.5, 5., 9.), color);
                    b.fill(Rect::new(x + 5.5, y - 4.5, 1.5, 9.), color);
                }
                self.hit(rect, id);
            }
        }
    }
    fn stats_panel(&mut self, b: &mut Brush) {
        let t = self.theme.clone();
        self.update_stats();
        let selected = self.stats.selection.is_some();
        let mut width = 141.0f32;
        let mut digits = gpui::font(".SystemUIFont");
        digits.features =
            gpui::FontFeatures::new([(gpui::FontFeatureTag::expect_valid(*b"tnum"), 1)]);
        for unit in ["Minutes", "Lines", "Words", "Characters"] {
            let (n, _) = self.statistic(unit, false);
            let text_width = f32::from(b.line(&n.to_string(), digits.clone(), 12., t.fg).width());
            width = width.max(104. + text_width.ceil());
        }
        let height = if selected { 140. } else { 79. };
        let y = if self.overlay.stats_bottom {
            self.view.bottom() - height - 4.
        } else {
            30.
        };
        let r = Rect::new(self.screen.w - width - 7., y, width, height);
        let bg = if t.dark { 0x303033 } else { 0xeeeeef };
        let fg = if t.dark { 0xf1f1f3 } else { 0x303337 };
        let rule = if t.dark { 0x4c4d50 } else { 0xd9dbdc };
        b.shadow(r, 6., 60);
        b.stroke(r, 6., bg, mix(bg, fg, 0.32), 0.5);
        self.hit(r, "noop");
        if selected {
            b.fill(Rect::new(r.x + 1., r.y + 77.5, r.w - 2., 2.), rule);
            b.label(
                Rect::new(r.x + 21., r.y + 84., r.w - 24., 17.),
                self.tr("In Selection", "所选文本"),
                12.,
                mix(bg, fg, 0.38),
            );
        }
        let units = [
            "Minutes",
            "Lines",
            "Words",
            "Characters",
            "Words",
            "Characters",
        ];
        for (i, unit) in units
            .into_iter()
            .take(if selected { 6 } else { 4 })
            .enumerate()
        {
            let is_selection = i >= 4;
            let row = Rect::new(
                r.x + 1.,
                r.y + 5. + i as f32 * 17. + if is_selection { 29. } else { 0. },
                r.w - 2.,
                17.,
            );
            let id = format!("unit:{unit}");
            let hover = self.hover == id && row.contains(self.mouse.0, self.mouse.1);
            if hover {
                b.round(row.inset(0.5), 3., 0x1479ef);
            }
            let color = if hover { 0xffffff } else { fg };
            let (n, name) = self.statistic(unit, is_selection);
            let number = b.line(&n.to_string(), digits.clone(), 12., color);
            let right = r.right() - 87.5;
            b.draw(
                &number,
                right - f32::from(number.width()),
                row.y - 0.25,
                17.,
            );
            b.label(
                Rect::new(r.right() - 84., row.y, 82., 17.),
                name,
                12.,
                color,
            );
            if !is_selection && self.prefs.get("unit") == unit {
                b.icon(
                    Rect::new(r.x + 1.5, row.y, 15., 17.),
                    "checkmark",
                    11.,
                    color,
                );
            }
            self.hit(row, &id);
        }
    }
    fn toolbar(&mut self, b: &mut Brush) {
        let t = self.theme.clone();
        let compact = self.view.w < 412.;
        let width = if compact {
            (self.view.w - 16.).min(236.)
        } else {
            373.5
        };
        let position = if compact {
            (self.view.w - width) / 2.
        } else {
            (self.view.w / 2. - 159.5).min(self.view.w - width - 8.)
        };
        let r = Rect::new(self.view.x + position, self.view.bottom() - 50., width, 36.);
        b.shadow(r, 18., 15);
        b.stroke(r, 18., t.panel, mix(t.panel, t.fg, 0.15), 1.);
        self.hit(r, "noop");
        let mut x = r.x + 7.;
        let items: &[&str] = if compact {
            &[
                "paragraph-menu",
                "-",
                "bold",
                "italic",
                "code",
                "link",
                "-",
                "more-menu",
            ]
        } else {
            &[
                "paragraph-menu",
                "-",
                "bold",
                "italic",
                "code",
                "link",
                "-",
                "image-local",
                "quote",
                "list-menu",
                "-",
                "more-menu",
            ]
        };
        for &id in items {
            if id == "-" {
                b.fill(Rect::new(x + 4., r.y + 9., 1., 18.), mix(t.bg, t.fg, 0.19));
                x += 9.;
                continue;
            }
            if id == "paragraph-menu" && !compact {
                let rect = Rect::new(x, r.y + 3., 85., 29.);
                if self.hover == id {
                    b.round(rect, 7., mix(t.bg, t.fg, 0.08))
                }
                let label = match self.doc.index.lines[self.doc.line(self.doc.cursor())].kind {
                    Kind::Heading(n) => format!("{} {n}", self.tr("Heading", "标题")),
                    _ => self.tr("Paragraph", "段落").to_string(),
                };
                b.label_face(
                    Rect::new(x + 2., r.y + 3., 70., 29.),
                    &label,
                    12.46,
                    mix(t.fg, t.bg, 0.44),
                    gpui::font("Open Sans"),
                    1,
                );
                b.tool_glyph("arrow", x + 74., r.y + 18., mix(t.bg, t.fg, 0.42));
                self.hit(rect, id);
                x += 85.;
            } else {
                let sz = if compact {
                    (width - 32.) / 6.
                } else if id == "list-menu" {
                    38.5
                } else {
                    30.
                };
                let hit = Rect::new(x + 1., r.y + 3., sz - 2., 29.);
                let selected = self.is_checked(id);
                if self.hover == id || selected {
                    b.round(hit, 7., mix(t.panel, t.fg, 0.09))
                }
                let c = if selected {
                    t.accent
                } else {
                    mix(t.fg, t.bg, 0.40)
                };
                let center = x + sz / 2.;
                b.tool_glyph(id, center, r.y + 18., c);
                if id == "list-menu" {
                    b.tool_glyph("arrow", center + 8.25, r.y + 18., mix(t.bg, t.fg, 0.42));
                }
                self.hit(hit, id);
                x += sz;
            }
        }
    }
    fn current_table_rect(&self) -> Option<(Rect, Range<usize>, Vec<f32>)> {
        let (rect, widths) = self.page.active_table.as_ref()?;
        let n = self.doc.line(self.doc.cursor());
        if !self.doc.index.lines[n].kind.table() || self.modes.source {
            return None;
        }
        let screen = rect.slide(self.view.x - self.scroll_x, self.view.y - self.scroll);
        Some((screen, self.doc.index.group(n), widths.clone()))
    }
    pub(super) fn table_target(&self, column: bool, x: f32, y: f32) -> Option<usize> {
        let (area, group, widths) = self.current_table_rect()?;
        if !area.inset(-26.).contains(x, y) {
            return None;
        }
        if column {
            let mut right = area.x;
            for (index, width) in widths.iter().enumerate() {
                right += width;
                if x < right {
                    return Some(index);
                }
            }
            return Some(widths.len() - 1);
        }
        let index = self.page.positions[group.clone()]
            .partition_point(|&top| self.view.y + top - self.scroll <= y)
            .saturating_sub(1);
        Some(index.saturating_sub(1))
    }
    fn table_bar(&mut self, b: &mut Brush) {
        let Some((r, group, widths)) = self.current_table_rect() else {
            return;
        };
        if !r.inset(-28.).intersects(self.view) {
            return;
        }
        let x = r.x;
        let y = r.y - 26.;
        let t = self.theme.clone();
        if y >= self.view.y && y < self.view.bottom() - 26. {
            let resize = Rect::new((x - 25.).max(self.view.x), y, 22., 22.);
            let delete = Rect::new(r.right().min(self.view.right() - 23.), y, 22., 22.);
            for (id, icon, button) in [
                ("resize-table", "square.grid.3x3", resize),
                ("table-delete", "trash", delete),
            ] {
                b.fill(button, t.bg);
                self.button(b, button, id, icon, false)
            }
            let mut left = x;
            let Some(delimiter) = self
                .doc
                .index
                .lines
                .get(group.start + 1)
                .filter(|l| l.kind == Kind::Delimiter)
                .map(|l| l.raw.clone())
            else {
                return;
            };
            let cells = markdown::cells(&delimiter);
            for (col, &width) in widths.iter().enumerate() {
                let raw = cells
                    .get(col)
                    .map(|r| &delimiter[r.clone()])
                    .unwrap_or_default();
                let mut bx = left + 4.;
                left += width;
                for (alignment, icon, active) in [
                    (
                        "left",
                        "text.alignleft",
                        raw.starts_with(':') && !raw.ends_with(':'),
                    ),
                    (
                        "center",
                        "text.aligncenter",
                        raw.starts_with(':') && raw.ends_with(':'),
                    ),
                    (
                        "right",
                        "text.alignright",
                        !raw.starts_with(':') && raw.ends_with(':'),
                    ),
                ] {
                    let button = Rect::new(bx, y, 21., 22.);
                    bx += 21.;
                    if button.x < resize.right() || button.right() > delete.x {
                        continue;
                    }
                    let id = format!("column-{alignment}:{col}");
                    b.fill(button, t.bg);
                    if self.hover == id {
                        b.round(button, 3., mix(t.fg, t.bg, 0.93));
                    }
                    b.icon(button, icon, 13., if active { t.accent } else { t.fg });
                    self.hit(button, &id)
                }
            }
        }
        let dragging = self
            .drag
            .as_deref()
            .is_some_and(|d| d.starts_with("table-"));
        if !dragging && !r.inset(-26.).contains(self.mouse.0, self.mouse.1) {
            return;
        }
        let drag_col = self
            .drag
            .as_deref()
            .is_some_and(|d| d.starts_with("table-col:"));
        let target = if dragging {
            self.table_target(drag_col, self.mouse.0, self.mouse.1)
        } else {
            None
        };
        b.clip(self.view, |b| {
            let mut right = x;
            for (col, &cw) in widths.iter().enumerate() {
                let left = right;
                right += cw;
                let id = format!("table-col:{col}");
                let handle = Rect::new(left + cw / 2. - 12., r.y - 4., 24., 10.);
                let hot = self.hover == id || self.drag.as_deref() == Some(&id);
                b.round(
                    Rect::new(handle.x + 3., handle.y + 2., 18., 4.),
                    2.,
                    if hot {
                        t.focus
                    } else {
                        mix(t.muted, t.bg, 0.57)
                    },
                );
                self.hit(handle, &id);
                if drag_col && target == Some(col) {
                    b.alpha(Rect::new(left, r.y, cw, r.h), t.focus, 30)
                }
            }
            let mut row = 0;
            for i in group.clone() {
                if self.doc.index.lines[i].kind == Kind::Delimiter {
                    continue;
                }
                let top = self.view.y + self.page.positions[i] - self.scroll;
                let bottom = if i + 1 < group.end {
                    self.view.y + self.page.positions[i + 1] - self.scroll
                } else {
                    r.bottom()
                };
                let id = format!("table-row:{row}");
                let handle = Rect::new(x - 12., (top + bottom) / 2. - 12., 12., 24.);
                if self.view.intersects(handle) {
                    let hot = self.hover == id || self.drag.as_deref() == Some(&id);
                    b.round(
                        Rect::new(x - 8., handle.y + 3., 4., 18.),
                        2.,
                        if hot {
                            t.focus
                        } else {
                            mix(t.muted, t.bg, 0.57)
                        },
                    );
                    self.hit(handle, &id);
                }
                if !drag_col && target == Some(row) {
                    b.alpha(Rect::new(x, top, r.w, bottom - top), t.focus, 30)
                }
                row += 1;
            }
        });
    }
    pub(super) fn draw_field(&mut self, b: &mut Brush, id: usize, rect: Rect, placeholder: &str) {
        let t = &self.theme;
        let focused = self.field == Some(id);
        let field = &mut self.fields[id];
        field.rect = rect;
        let doc = field.doc.as_ref().unwrap();
        let stroke = if focused {
            mix(t.focus, t.panel, 0.23)
        } else {
            mix(t.fg, t.panel, if self.settings { 0.57 } else { 0.4 })
        };
        if id == SIDE && self.side.kind == SideKind::Search {
            b.fill(
                Rect::new(rect.x + 3., rect.bottom() - 1., rect.w - 3., 1.),
                if focused { t.focus } else { t.rule },
            );
        } else if !matches!(id, FIND | REPLACE)
            || self.screen.w - self.view.x < 431.
            || !self.search.visible
        {
            b.stroke(
                rect,
                if id == QUICK {
                    0.
                } else if id == LANGUAGE {
                    3.
                } else if self.settings {
                    4.
                } else {
                    6.
                },
                if t.dark || id == LANGUAGE {
                    t.block
                } else {
                    0xffffff
                },
                if id == QUICK {
                    mix(t.panel, t.fg, 0.165)
                } else if id == LANGUAGE && focused && !t.dark {
                    0x4389ec
                } else {
                    stroke
                },
                if focused && !matches!(id, LANGUAGE | QUICK) {
                    2.
                } else {
                    1.
                },
            );
        }
        field.page = Page::field(
            b.w,
            doc,
            t,
            &self.prefs,
            rect.w - 14.,
            if id == QUICK || (id == SIDE && self.side.kind == SideKind::Search) {
                14.
            } else if matches!(id, FIND | REPLACE) {
                12.
            } else if id == LANGUAGE {
                12.5
            } else {
                13.
            },
            id == LANGUAGE,
        );
        let caret = field.page.caret(doc.cursor());
        field.offset = field
            .offset
            .min(caret.x)
            .max(caret.x - rect.w + 17.)
            .max(0.);
        if id == LANGUAGE && field.page.wide < rect.w - 4. {
            field.offset = (field.page.wide - rect.w + 2.) / 2.
        }
        let x = rect.x + if id == QUICK { 6. } else { 7. } - field.offset;
        let y = rect.y
            + (rect.h - field.page.height) / 2.
            + if id == LANGUAGE && t.fence_face() == "Courier" {
                1.
            } else {
                0.
            };
        if doc.is_empty() {
            b.label(
                Rect::new(rect.x + 8., rect.y, rect.w - 14., rect.h),
                placeholder,
                13.,
                mix(t.muted, t.bg, 0.24),
            )
        }
        field.page.paint(
            b,
            doc,
            t,
            PaintOptions {
                area: rect.inset(3.),
                offset: (x, y),
                is_focused: focused,
                blink: self.blink,
                matches: &[],
                spelling: &[],
                field: true,
            },
        );
        self.hit(rect, &format!("field:{id}"));
    }
    fn search_bar(&mut self, b: &mut Brush, left: f32, bar: f32) {
        let width = self.screen.w - left;
        let t = self.theme.clone();
        if width >= 431. {
            self.wide_search(b, left, bar);
            return;
        }
        let y = bar + 4.;
        let w = (width - 148.).max(72.);
        let outer = Rect::new(left, bar, width, self.view.y - bar);
        b.fill(outer, t.aside);
        b.fill(Rect::new(left, self.view.y - 1., width, 1.), t.rule);
        self.hit(outer, "noop");
        self.button(
            b,
            Rect::new(left + 4., y, 26., 30.),
            "toggle-replace",
            if self.search.replace {
                "chevron.down"
            } else {
                "chevron.right"
            },
            false,
        );
        self.draw_field(
            b,
            FIND,
            Rect::new(left + 33., y, w, 30.),
            self.tr("Find", "查找"),
        );
        let x = left + 38. + w;
        {
            let mut xx = x - 2.;
            for (id, icon) in [
                ("find-options", "ellipsis.circle"),
                ("prev", "chevron.up"),
                ("next", "chevron.down"),
                ("escape", "xmark"),
            ] {
                self.button(
                    b,
                    Rect::new(xx, y + 1., 25., 28.),
                    id,
                    icon,
                    id == "find-options"
                        && (self.search.case || self.search.words || self.search.regex),
                );
                xx += 27.;
            }
            if self.search.replace {
                self.draw_field(
                    b,
                    REPLACE,
                    Rect::new(left + 33., y + 36., w, 30.),
                    self.tr("Replace with", "替换为"),
                );
                self.text_button(
                    b,
                    Rect::new(x + 1., y + 37., 49., 28.),
                    "replace-one",
                    self.tr("Replace", "替换"),
                    false,
                );
                self.text_button(
                    b,
                    Rect::new(x + 54., y + 37., 49., 28.),
                    "replace-all",
                    self.tr("All", "全部"),
                    false,
                );
            }
        }
    }

    fn wide_search(&mut self, b: &mut Brush, left: f32, bar: f32) {
        let t = self.theme.clone();
        let edge = self.screen.w;
        let width = edge - left;
        let strip = Rect::new(left, bar, width, self.view.y - bar);
        b.fill(strip, t.bg);
        self.hit(strip, "noop");
        for (i, alpha) in [66, 38, 18, 9, 4, 2].into_iter().enumerate() {
            b.alpha(Rect::new(left, self.view.y + i as f32, width, 1.), 0, alpha)
        }
        let mode = Rect::new(left + 13., bar, 76., 26.);
        if self.hover == "find-mode" {
            b.round(mode, 4., mix(t.bg, t.fg, 0.06))
        }
        b.label_face(
            Rect::new(left + 10., bar, 58., 26.),
            self.tr("Search", "查找"),
            12.,
            t.fg,
            gpui::font("Open Sans"),
            2,
        );
        b.tool_glyph("arrow", left + 78., bar + 14.5, t.fg);
        self.hit(mode, "find-mode");
        let field = Rect::new(left + 98., bar, width - 269., 26.);
        // Text layout and IME rectangles use the part of the field that
        // remains visible beside the three match switches.
        let draw = |ed: &mut Self, b: &mut Brush, id, r: Rect, options, placeholder: &str| {
            let focus = ed.field == Some(id);
            let line = if focus {
                if t.dark { t.focus } else { 0x66afe8 }
            } else {
                mix(t.bg, t.fg, 0.26)
            };
            if focus {
                b.w.paint_drop_shadows(
                    r.gp(),
                    1.0.into(),
                    &[gpui::BoxShadow {
                        color: gpui::rgba((line << 8) | 128).into(),
                        offset: gpui::point(gpui::px(0.), gpui::px(0.)),
                        blur_radius: gpui::px(8.),
                        spread_radius: gpui::px(0.),
                        inset: false,
                    }],
                );
            }
            let bg = if t.dark { t.block } else { 0xffffff };
            b.stroke(r, 1., bg, line, 1.);
            b.fill(
                Rect::new(r.x + 1., r.y + 1., r.w - 2., 1.),
                mix(bg, t.fg, 0.07),
            );
            ed.hit(r, &format!("field:{id}"));
            ed.draw_field(
                b,
                id,
                Rect::new(r.x + 6., r.y, r.w - if options { 88. } else { 9. }, r.h),
                placeholder,
            );
        };
        draw(self, b, FIND, field, true, self.tr("Find", "查找"));
        for (i, (id, on)) in [
            ("case", self.search.case),
            ("words", self.search.words),
            ("regex", self.search.regex),
        ]
        .into_iter()
        .enumerate()
        {
            let r = Rect::new(edge - 253. + i as f32 * 27., bar + 4., 24., 19.);
            let border = mix(t.bg, t.fg, if self.hover == id { 0.29 } else { 0.17 });
            let fill = if on {
                border
            } else if self.hover == id {
                mix(t.bg, t.fg, 0.06)
            } else {
                t.bg
            };
            b.stroke(r, 2.5, fill, border, 1.);
            let ink = if on {
                if t.dark { 0xffffff } else { 0x141414 }
            } else {
                t.fg
            };
            match i {
                1 => {
                    for dx in [4., 7., 10., 13., 16., 19.] {
                        b.fill(
                            Rect::new(r.x + dx, r.y + 4.5, 1., 5.5),
                            if dx == 4. || dx == 19. {
                                mix(t.bg, ink, 0.65)
                            } else {
                                ink
                            },
                        );
                    }
                    b.fill(Rect::new(r.x + 6., r.y + 12.5, 12., 1.), ink);
                }
                2 => b.label_with(r.slide(0., -1.), "(.*)", 13., ink, true, 1),
                _ => b.label_with(r.slide(0., -1.), "Aa", 13., ink, true, 1),
            }
            self.hit(r.inset(-1.), id)
        }
        for (id, dx, icon) in [
            ("prev", 153., "chevron.up"),
            ("next", 126., "chevron.down"),
            ("escape", 16.5, "xmark"),
        ] {
            let r = Rect::new(edge - dx - 13., bar + 1., 26., 25.);
            if self.hover == id {
                b.round(r, 4., mix(t.bg, t.fg, 0.07))
            }
            b.icon(
                r.slide(-0.5, -0.5),
                icon,
                if id == "escape" { 12. } else { 14. },
                t.fg,
            );
            self.hit(r, id)
        }
        let n = self.search.matches.len();
        let mut count = if self.search.error {
            "!".into()
        } else if n == 0 {
            "0".into()
        } else {
            let i = self
                .search
                .matches
                .partition_point(|r| r.start < self.doc.sel.range().start)
                .min(n - 1);
            format!("{} / {n}", i + 1)
        };
        if count.len() > 11 {
            count = count.replace(' ', "")
        }
        let pt = match count.len() {
            0..=9 => 12.,
            10..=12 => 10.5,
            _ => 9.,
        };
        b.label_face(
            Rect::new(edge - 107., bar, 89., 26.),
            &count,
            pt,
            if self.search.error { 0xd04444 } else { t.fg },
            gpui::font("Open Sans"),
            1,
        );
        if self.search.replace {
            let second = field.slide(0., 31.);
            draw(
                self,
                b,
                REPLACE,
                second,
                false,
                self.tr("Replace with", "替换为"),
            );
            self.text_button(
                b,
                Rect::new(edge - 161., second.y, 69., 26.),
                "replace-one",
                self.tr("Replace", "替换"),
                false,
            );
            self.text_button(
                b,
                Rect::new(edge - 87., second.y, 81., 26.),
                "replace-all",
                self.tr("Replace All", "全部替换"),
                false,
            );
        }
    }
}

impl Editor {
    fn inline_math(&mut self, b: &mut Brush, dx: f32, dy: f32) {
        use crate::media::Resource;
        let Some(preview) = self.page.preview.as_ref() else {
            return;
        };
        let caret = self.page.caret(self.doc.cursor()).slide(dx, dy);
        let area = self.view.inset(6.);
        if !caret.intersects(area) {
            return;
        }
        let (width, height) = match preview {
            Resource::Ready { width, height, .. } => (*width, *height),
            Resource::Error(_) => (270., 24.),
            Resource::Waiting => return,
        };
        let scale = ((area.w - 24.).max(16.) / width)
            .min((area.h * 0.34) / height)
            .min(1.);
        let w = width * scale + 24.;
        let h = height * scale + 16.;
        let x = (caret.x - w * 0.5).min(area.right() - w).max(area.x);
        let y = if caret.y - h - 6. >= area.y {
            caret.y - h - 6.
        } else {
            caret.bottom() + 5.
        };
        let r = Rect::new(x, y, w, h);
        let t = &self.theme;
        b.shadow(r, 7., 32);
        b.stroke(r, 7., t.bg, t.rule, 1.);
        match preview {
            Resource::Ready { image, .. } => {
                b.image(Rect::new(x + 12., y + 8., w - 24., h - 16.), image.clone())
            }
            Resource::Error(message) => b.center(r.inset(8.), message, 12., 0xc1483b),
            Resource::Waiting => (),
        }
        self.hit(r, "math-menu")
    }
    fn language_ui(&mut self, b: &mut Brush) {
        let Some(anchor) = self
            .page
            .art
            .iter()
            .find(|art| art.action.as_deref() == Some("language"))
            .map(|art| art.rect)
        else {
            self.field = None;
            return;
        };
        let mut r = anchor.slide(self.view.x - self.scroll_x, self.view.y - self.scroll);
        r.y = r.y.clamp(
            self.view.y + 3.,
            (self.view.bottom() - r.h - 3.).max(self.view.y + 3.),
        );
        let t = self.theme.clone();
        b.stroke(r, 3., t.block, mix(t.rule, t.block, 0.6), 1.);
        let input = Rect::new(r.x + 20., r.y + 3., r.w - 41., r.h - 5.);
        self.draw_field(b, LANGUAGE, input, self.tr("Language", "语言"));
        let count = self.language_suggestions.len().min(7);
        if count == 0 {
            return;
        }
        let h = 8. + 25. * count as f32;
        let y = if r.bottom() + h + 8. > self.view.bottom() {
            r.y - h - 3.
        } else {
            r.bottom() + 4.
        };
        let rect = Rect::new(r.x, y, r.w, h);
        b.shadow(rect, 7., 44);
        b.stroke(rect, 7., t.panel, t.rule, 1.);
        self.hit(rect, "noop");
        let first = self
            .language_index
            .map_or(0, |i| (i + 1).saturating_sub(count));
        for n in first..first + count {
            let item = Rect::new(
                rect.x + 4.,
                y + 4. + (n - first) as f32 * 25.,
                r.w - 8.,
                25.,
            );
            let id = format!("syntax:{n}");
            let hot = self.language_index == Some(n) || self.hover == id;
            if hot {
                b.round(item, 4., t.focus)
            }
            b.label(
                item.slide(9., 0.),
                &self.language_suggestions[n],
                13.,
                if hot { 0xffffff } else { t.fg },
            );
            self.hit(item, &id);
        }
    }
}

impl Editor {
    pub(super) fn hover_text(&self) -> Option<String> {
        if self.overlay.popup.as_ref().is_some_and(|p| p.locations) {
            return self.location_tip();
        }
        if self.drag.is_some()
            || self.overlay.popup.is_some()
            || self.overlay.dialog.is_some()
            || self.overlay.quick
        {
            return None;
        }
        let (x, y) = self.mouse;
        let id = self.hit_id(x, y);
        if id.is_empty() && self.field.is_none() && self.view.contains(x, y) {
            let p = self.mouse_offset(x, y);
            let r = self
                .page
                .row_at(p)?
                .rect
                .slide(self.view.x - self.scroll_x, self.view.y - self.scroll);
            if !r.inset(-2.).contains(x, y) {
                return None;
            }
            let target = self.local_link(p)?;
            if let Some(tag) = target.strip_prefix("#^") {
                let start = format!("[^{tag}]:");
                let text = self
                    .doc
                    .index
                    .lines
                    .iter()
                    .find_map(|l| l.raw.trim_start().strip_prefix(&start))?;
                return Some(format!(
                    "{tag}   {}",
                    crate::export::plain(text.trim()).trim()
                ));
            }
            if target.starts_with("data:") {
                return None;
            }
            let action = if self.prefs.on("ctrlLink") {
                self.tr("⌘-click to open", "按住 ⌘ 点按以打开")
            } else {
                self.tr("Click to open", "点按以打开")
            };
            return Some(format!(
                "{action}   {}",
                target.chars().take(256).collect::<String>()
            ));
        }
        if let Some(i) = id
            .strip_prefix("side:")
            .and_then(|s| s.parse::<usize>().ok())
        {
            let entry = self.side.items.get(i)?;
            return Some(
                entry
                    .path
                    .as_ref()
                    .map(|p| p.display().to_string())
                    .unwrap_or_else(|| entry.text.clone()),
            );
        }
        let text = match id.as_str() {
            "reveal" | "title" => return self.file.path.as_ref().map(|p| p.display().to_string()),
            "paragraph-menu" => self.tr("Paragraph style", "段落样式"),
            "list-menu" => self.tr("List style", "列表样式"),
            "more-menu" => self.tr("More formatting options", "更多格式"),
            "statistics" => self.tr("Word count", "字数统计"),
            "locations" => self.tr("Actions and Recent Locations", "操作和最近位置"),
            "root-new" => self.tr("New File", "新建文件"),
            "resize-table" => self.tr("Resize table", "调整表格大小"),
            "find-options" => self.tr("Search options", "搜索选项"),
            "find-mode" | "toggle-replace" => self.tr("Find and Replace", "查找与替换"),
            "inspect-choose" => self.tr("Select a CSS sample", "选择 CSS 样本"),
            "inspect-copy" => self.tr("Copy properties", "复制属性"),
            "inspect-rule" => self.tr("Preview CSS", "预览 CSS"),
            "inspect-reload" => self.tr("Reload theme", "重新加载主题"),
            "themes" => self.tr("Open Themes Folder", "打开主题文件夹"),
            "case" | "folder-case" => self.tr("Match case", "区分大小写"),
            "words" | "folder-words" => self.tr("Whole words", "全字匹配"),
            "regex" | "folder-regex" => self.tr("Regular expression", "正则表达式"),
            _ if id.starts_with("play-toggle:") => self.tr("Play / Pause", "播放或暂停"),
            _ if id.starts_with("play-cc:") => self.tr("Subtitles and captions", "字幕和说明"),
            _ if id.starts_with("play-mute:") => self.tr("Mute / Unmute", "静音或取消静音"),
            _ if id.starts_with("column-left:") => self.tr("Align Left", "左对齐"),
            _ if id.starts_with("column-center:") => self.tr("Align Center", "居中"),
            _ if id.starts_with("column-right:") => self.tr("Align Right", "右对齐"),
            _ if id.starts_with("table-row:") => self.tr("Drag to move row", "拖动以移动行"),
            _ if id.starts_with("table-col:") => self.tr("Drag to move column", "拖动以移动列"),
            _ if menus::lookup(&id).is_some() => {
                let item = self.option(&id);
                return Some(if item.key.is_empty() || item.key == "›" {
                    item.label
                } else {
                    format!("{}   {}", item.label, item.key)
                });
            }
            _ => return None,
        };
        Some(text.into())
    }
}

impl Editor {
    fn statusbar(&mut self, b: &mut Brush) {
        self.update_stats();
        let t = self.theme.clone();
        let bar = Rect::new(self.view.x, self.view.bottom(), self.view.w, 25.);
        b.fill(bar, t.bg);
        b.fill(Rect::new(bar.x, bar.y, bar.w, 0.7), t.rule);
        self.hit(bar, "noop");
        let left = bar.x + 7.;
        for (i, (id, icon, on)) in [
            ("sidebar", "sidebar.left", self.side.open),
            (
                "source",
                "chevron.left.forwardslash.chevron.right",
                self.modes.source,
            ),
            ("focus", "scope", self.modes.focus),
            ("writer", "text.cursor", self.modes.writer),
        ]
        .iter()
        .enumerate()
        {
            if bar.w < 275. && i > 1 {
                break;
            }
            let r = Rect::new(left + i as f32 * 29., bar.y + 2., 25., 21.);
            b.icon(
                r,
                icon,
                12.,
                if *on || self.hover == *id {
                    t.accent
                } else {
                    t.muted
                },
            );
            self.hit(r, id);
        }
        if bar.w > 480. {
            let p = self.doc.cursor();
            let ln = self.doc.line(p);
            let column = self
                .doc
                .slice(self.doc.line_bounds(ln).start..p)
                .graphemes(true)
                .count();
            let position = if self.prefs.zh() {
                format!("第 {} 行，第 {} 列", ln + 1, column + 1)
            } else {
                format!("Ln {}, Col {}", ln + 1, column + 1)
            };
            let r = Rect::new(left + 126., bar.y, 146., 25.);
            b.label(r, &position, 11., t.muted);
            self.hit(r, "line-jump");
        }
        let r = Rect::new(bar.right() - 116., bar.y, 103., 25.);
        b.label_with(
            r,
            &self.stat_label(self.prefs.get("unit")),
            11.,
            t.muted,
            false,
            2,
        );
        self.hit(r, "statistics");
        if bar.w > 535. {
            let r = Rect::new(bar.right() - 174., bar.y, 51., 25.);
            b.center(
                r,
                if self.doc.eol == "\r\n" { "CRLF" } else { "LF" },
                11.,
                t.muted,
            );
            self.hit(r, "eol");
            let r = Rect::new(bar.right() - 261., bar.y, 85., 25.);
            b.center(r, &self.file.encoding, 11., t.muted);
            self.hit(r, "encoding");
        }
    }
    pub(super) fn properties(&mut self, side: bool) {
        let selected = if side {
            self.context_path.as_deref()
        } else {
            self.file.path.as_deref()
        };
        let title = selected.map(storage::name).unwrap_or_else(|| self.title());
        let details = if let Some(p) = selected {
            let value = mac::call("properties", json!({"path":p}));
            format!(
                "{}   ·   {}\n{}   {}\n{}   {}\n{}",
                value["kind"].as_str().unwrap_or(""),
                value["size"].as_str().unwrap_or(""),
                self.tr("Created", "创建时间"),
                value["created"].as_str().unwrap_or("—"),
                self.tr("Modified", "修改时间"),
                value["modified"].as_str().unwrap_or("—"),
                p.display()
            )
        } else {
            format!(
                "{}  ·  {} {}\n{}  ·  {}",
                self.file.encoding,
                self.doc.len(),
                self.tr("bytes", "字节"),
                self.doc.lines(),
                self.tr("lines", "行")
            )
        };
        self.prompt("info", &title, &details, &[], self.tr("OK", "好"), "")
    }
}
