//! NSFileVersion supplies the original data. The browser uses independent,
//! read-only layouts. Browsing, copying, and cancelling never edit the buffer.
use super::*;

struct Revision {
    path: PathBuf,
    label: String,
    token: u64,
}
struct Preview {
    doc: Document,
    media: Media,
    page: Page,
    area: Rect,
    scroll: f32,
    align: bool,
    dirty: bool,
}
impl Preview {
    fn new(text: &str, prefs: &Prefs) -> Self {
        let mut doc = Document::new(text);
        doc.apply_markdown(prefs);
        doc.readonly = true;
        Self {
            doc,
            media: Media::default(),
            page: Page::default(),
            area: Rect::default(),
            scroll: 0.,
            align: true,
            dirty: true,
        }
    }
    fn move_by(&mut self, dy: f32) {
        self.align = false;
        self.scroll = (self.scroll + dy).clamp(0., (self.page.height - self.area.h).max(0.));
    }
    fn clear(&mut self, w: &mut Window) {
        self.media.clear();
        self.media.tick(w);
    }
    fn show(
        &mut self,
        b: &mut Brush,
        area: Rect,
        editor: &Editor,
        difference: Option<usize>,
        source: bool,
    ) {
        self.area = area;
        let theme = &editor.theme;
        if self.page.width != area.w || self.dirty {
            // Do not initiate a remote request for content in an earlier version.
            let mut prefs = editor.prefs.clone();
            prefs.set("online", false);
            self.page = Typesetter {
                window: b.w,
                doc: &self.doc,
                theme,
                prefs: &prefs,
                mode: Modes {
                    source,
                    zoom: 0.8,
                    ..Modes::default()
                },
                media: &mut self.media,
                path: editor.file.path.as_deref(),
            }
            .build(area.w);
            self.dirty = false;
        }
        let line = difference
            .and_then(|n| self.doc.index.lines.get(n).map(|l| l.start))
            .unwrap_or(self.doc.len());
        let mark = self.page.caret(line);
        if self.align {
            self.scroll = if difference.is_some() {
                if mark.y < area.h * 0.70 {
                    0.
                } else {
                    mark.y - area.h * 0.28
                }
            } else {
                0.
            };
        }
        self.scroll = self.scroll.clamp(0., (self.page.height - area.h).max(0.));
        b.fill(area, theme.bg);
        if difference.is_some() {
            b.clip(area, |b| {
                let y = area.y + mark.y - self.scroll;
                b.alpha(Rect::new(area.x, y, area.w, mark.h), theme.focus, 22);
                b.fill(Rect::new(area.x, y, 2.5, mark.h), theme.focus);
            });
        }
        self.page.paint(
            b,
            &self.doc,
            theme,
            PaintOptions {
                area,
                offset: (area.x, area.y - self.scroll),
                is_focused: false,
                blink: false,
                matches: &[],
                spelling: &[],
                field: false,
            },
        );
        if self.page.height > area.h {
            let h = (area.h * area.h / self.page.height).max(15.).min(area.h);
            let top = area.y + (area.h - h) * self.scroll / (self.page.height - area.h);
            b.round(
                Rect::new(area.right() - 6., top, 4., h),
                2.,
                mix(theme.bg, theme.fg, 0.31),
            );
        }
    }
}

pub(super) struct Browser {
    path: PathBuf,
    revision: u64,
    items: Vec<Revision>,
    index: usize,
    source: bool,
    show_current: bool,
    pub confirming: bool,
    error: Option<String>,
    difference: Option<usize>,
    current: Preview,
    prior: Option<Preview>,
}
impl Browser {
    fn select(&mut self, index: usize, editor: &Editor, w: &mut Window) {
        if let Some(mut old) = self.prior.take() {
            old.clear(w);
        }
        self.index = index.min(self.items.len() - 1);
        self.show_current = false;
        self.current.align = true;
        self.difference = None;
        self.error = None;
        let item = &self.items[self.index];
        let content =
            storage::read_version(&self.path, &item.path, item.token, &editor.file.encoding);
        match content {
            Err(error) => self.error = Some(error.to_string()),
            Ok(text) => {
                let previous = Preview::new(&text, &editor.prefs);
                let a = &self.current.doc.index.lines;
                let b = &previous.doc.index.lines;
                let i = a
                    .iter()
                    .zip(b)
                    .take_while(|(l, r)| l.raw == r.raw && l.eol == r.eol)
                    .count();
                self.difference = (i < a.len().max(b.len())).then_some(i);
                self.prior = Some(previous);
            }
        }
    }
    pub fn pending(&self) -> bool {
        self.current.media.pending() || self.prior.as_ref().is_some_and(|v| v.media.pending())
    }
    pub fn tick(&mut self, w: &mut Window) -> bool {
        let mut changed = false;
        for view in std::iter::once(&mut self.current).chain(self.prior.as_mut()) {
            if view.media.tick(w) {
                view.dirty = true;
                changed = true;
            }
        }
        changed
    }
    pub fn clear(&mut self, w: &mut Window) {
        self.current.clear(w);
        if let Some(p) = &mut self.prior {
            p.clear(w);
        }
    }
    pub fn wheel(&mut self, x: f32, y: f32, dy: f32) {
        for view in std::iter::once(&mut self.current).chain(self.prior.as_mut()) {
            if view.area.contains(x, y) {
                view.move_by(-dy);
            }
        }
    }
}

impl Editor {
    pub(super) fn browse_versions(&mut self, w: &mut Window) {
        let Some(path) = self.file.path.clone() else {
            return;
        };
        let versions = mac::call("versions", json!({"path":path}));
        let items: Vec<_> = versions
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|v| {
                Some(Revision {
                    path: PathBuf::from(v["path"].as_str()?),
                    label: v["date"].as_str()?.into(),
                    token: v["token"].as_u64()?,
                })
            })
            .collect();
        if items.is_empty() {
            self.notify(self.tr("No earlier versions", "无历史版本"));
            return;
        }
        let mut history = Browser {
            path,
            revision: self.doc.revision,
            items,
            index: 0,
            source: self.modes.source,
            error: None,
            show_current: false,
            confirming: false,
            difference: None,
            current: Preview::new(&self.doc.disk_text(), &self.prefs),
            prior: None,
        };
        history.select(0, self, w);
        self.prompt("history", "", "", &[], "", "");
        self.overlay.dialog.as_mut().unwrap().history = Some(Box::new(history));
    }
    pub(super) fn version_action(&mut self, id: &str, w: &mut Window, cx: &mut Context<Self>) {
        let mut dialog = self.overlay.dialog.take().unwrap();
        let history = dialog.history.as_deref_mut().unwrap();
        let n = history.index;
        if history.confirming {
            if id == "history-confirm-delete" && !self.doc.readonly {
                let selected = &history.items[n];
                let ok = self.file.path.as_ref() == Some(&history.path)
                    && self.file.saved == storage::stamp(&history.path)
                    && mac::call(
                        "remove-version",
                        json!({"path":history.path,"versionPath":selected.path,"token":selected.token}),
                    ) == true;
                history.confirming = false;
                if ok {
                    history.items.remove(n);
                    if history.items.is_empty() {
                        history.clear(w);
                        cx.notify();
                        return;
                    }
                    history.select(n, self, w);
                } else {
                    self.notify(self.tr(
                        "The selected version could not be removed.",
                        "无法删除选中的版本。",
                    ));
                }
            } else if matches!(id, "history-keep" | "enter" | "close") {
                history.confirming = false;
            }
            self.overlay.dialog = Some(dialog);
            cx.notify();
            return;
        }
        match id {
            "history-delete" if !self.doc.readonly => history.confirming = true,
            "history-older" | "right" | "down" if n + 1 < history.items.len() => {
                history.select(n + 1, self, w)
            }
            "history-newer" | "left" | "up" if n > 0 => history.select(n - 1, self, w),
            "history-dates" => {
                let mut items: Vec<_> = history
                    .items
                    .iter()
                    .enumerate()
                    .map(|(i, item)| {
                        let mut c = Choice::new(&format!("history-item:{i}"), &item.label, "clock");
                        c.checked = i == n;
                        c
                    })
                    .collect();
                items.push(Choice::separator());
                let mut source = Choice::new(
                    "history-source",
                    self.tr("Source Code Mode", "源代码模式"),
                    "chevron.left.forwardslash.chevron.right",
                );
                source.checked = history.source;
                items.push(source);
                if history.prior.is_some() {
                    items.push(Choice::new(
                        "secondary",
                        self.tr("Open a Copy", "打开副本"),
                        "doc.on.doc",
                    ));
                }
                if !self.doc.readonly {
                    let delete = menus::lookup("history-delete").unwrap();
                    items.push(Choice::new(
                        delete.id,
                        delete.title(&self.prefs),
                        delete.icon,
                    ));
                }
                self.popup(items, (self.screen.w * 0.5 - 115., 73.));
                if let Some(pop) = self.overlay.popup.as_mut() {
                    pop.scroll = (pop.item_offset(n) - 170.).max(0.);
                }
            }
            _ if id.starts_with("history-item:") => {
                if let Ok(i) = id["history-item:".len()..].parse::<usize>() {
                    history.select(i, self, w);
                }
            }
            "history-first" => {
                history.current.align = true;
                if let Some(old) = history.prior.as_mut() {
                    old.align = true;
                }
            }
            "history-toggle" | "tab" | "backtab" => history.show_current = !history.show_current,
            "history-source" | "source" => {
                history.source = !history.source;
                for view in std::iter::once(&mut history.current).chain(history.prior.as_mut()) {
                    view.dirty = true;
                    view.align = true;
                }
            }
            "pageup" | "pagedown" | "home" | "end" => {
                for view in std::iter::once(&mut history.current).chain(history.prior.as_mut()) {
                    let delta = match id {
                        "pageup" => -0.88 * view.area.h,
                        "pagedown" => 0.88 * view.area.h,
                        "home" => -view.page.height,
                        _ => view.page.height,
                    };
                    view.move_by(delta);
                }
            }
            "close" => {
                history.clear(w);
                cx.notify();
                return;
            }
            "secondary" if history.prior.is_some() => {
                history.clear(w);
                let source = history.prior.as_ref().unwrap().doc.disk_text();
                self.new_window(Start::Text(source), false, w, cx);
                cx.notify();
                return;
            }
            "enter" | "accept"
                if history.prior.is_some()
                    && !self.doc.readonly
                    && history.difference.is_some() =>
            {
                history.clear(w);
                if self.file.path.as_ref() != Some(&history.path)
                    || self.doc.revision != history.revision
                {
                    self.notify(self.tr(
                        "The document changed. Open Versions again.",
                        "文稿已更改，请重新打开历史版本。",
                    ));
                } else {
                    let old = &history.prior.as_ref().unwrap().doc;
                    // Restore exactly what was shown, never reopen the selected
                    // path after confirmation. Keep the current encoding and BOM.
                    self.doc.replace(0..self.doc.len(), &old.source());
                    self.doc.eol = old.eol;
                    self.doc.to(
                        history
                            .difference
                            .and_then(|i| old.index.lines.get(i))
                            .map_or(old.len(), |l| l.start),
                        false,
                    );
                    self.changed(true, w, cx);
                }
                cx.notify();
                return;
            }
            _ => (),
        }
        self.overlay.dialog = Some(dialog);
        cx.notify();
    }

    pub(super) fn versions_ui(&mut self, b: &mut Brush) {
        let mut modal = self.overlay.dialog.take().unwrap();
        let history = modal.history.as_deref_mut().unwrap();
        let (width, height) = (self.screen.w, self.screen.h);
        let dark = self.theme.dark;
        let (bg, fg, rule) = (
            self.theme.panel,
            self.theme.fg,
            mix(self.theme.panel, self.theme.fg, 0.2),
        );
        if width >= 795. {
            self.wide_versions(b, history);
            if history.confirming {
                self.confirm_version_delete(b, history);
            }
            self.overlay.dialog = Some(modal);
            return;
        }
        let edge = 12.;
        let sky = if dark { 0x101113 } else { 0x34373d };
        let footer = height - 51.;
        let top = if b.w.is_fullscreen() { 24. } else { 30. };
        self.hit(Rect::new(0., top, width, height - top), "noop");
        b.fill(Rect::new(0., top, width, height - top), sky);
        b.fill(Rect::new(0., top, width, 43.), bg);
        b.fill(Rect::new(0., top, width, 0.75), rule);
        let label = &history.items[history.index].label;
        let date_width = (width - 153.).clamp(106., 238.);
        let dates = Rect::new((width - date_width) * 0.5, top + 7., date_width, 28.);
        self.text_button(b, dates, "history-dates", &format!("{label}  ⌄"), false);
        let mut nav = |id: &str, icon: &str, x: f32, ok: bool| {
            let r = Rect::new(x, dates.y, 27., 28.);
            if ok {
                self.button(b, r, id, icon, false);
            } else {
                b.icon(r, icon, 14., mix(bg, fg, 0.26));
            }
        };
        nav(
            "history-newer",
            "chevron.left",
            dates.x - 33.,
            history.index > 0,
        );
        nav(
            "history-older",
            "chevron.right",
            dates.right() + 6.,
            history.index + 1 < history.items.len(),
        );
        self.button(
            b,
            Rect::new(width - 36., dates.y, 28., 28.),
            "history-source",
            "chevron.left.forwardslash.chevron.right",
            history.source,
        );
        if width >= 510. {
            b.label(
                Rect::new(17., top, (dates.x - 58.).max(0.), 43.),
                &format!(
                    "{}  {}/{}",
                    self.tr("Versions", "历史版本"),
                    history.index + 1,
                    history.items.len()
                ),
                13.,
                fg,
            );
        }
        let current = self.tr("Current Document", "当前文稿");
        let old = self.tr("Earlier Version", "历史版本");
        let paper = Rect::new(
            edge,
            top + 80.,
            width - edge * 2.,
            footer - top - 80. - edge,
        );
        history.current.area = Rect::default();
        if let Some(view) = history.prior.as_mut() {
            view.area = Rect::default();
        }
        let rect = paper;
        let is_current = history.show_current;
        {
            let heading = Rect::new(rect.x, rect.y - 37., rect.w, 37.);
            let (name, other) = if is_current {
                (current, old)
            } else {
                (old, current)
            };
            b.center(heading, &format!("{name}   ⇄   {other}"), 12., 0xffffff);
            self.hit(heading, "history-toggle");
            b.shadow(rect, 1., 85);
            if is_current {
                history
                    .current
                    .show(b, rect, self, history.difference, history.source);
            } else if let Some(previous) = history.prior.as_mut() {
                previous.show(b, rect, self, history.difference, history.source);
            } else {
                b.fill(rect, self.theme.bg);
                let message = history
                    .error
                    .as_deref()
                    .unwrap_or_else(|| self.tr("Version unavailable", "无法读取版本"));
                b.center(rect.inset(16.), message, 13., fg);
            }
        }
        b.fill(Rect::new(0., footer, width, 51.), bg);
        let buttons = if width < 460. {
            [71., 64., 109.]
        } else {
            [92., 78., 122.]
        };
        let mut x = width - 14.;
        for (i, (id, title, allowed)) in [
            (
                "accept",
                self.tr("Restore", "恢复"),
                !self.doc.readonly && history.prior.is_some() && history.difference.is_some(),
            ),
            ("cancel", self.tr("Done", "完成"), true),
            (
                "secondary",
                self.tr("Open a Copy", "打开副本"),
                history.prior.is_some(),
            ),
        ]
        .into_iter()
        .enumerate()
        {
            x -= buttons[i];
            let r = Rect::new(x, footer + 11., buttons[i], 29.);
            if allowed {
                self.text_button(b, r, id, title, i == 0);
            } else {
                b.stroke(r, 6., bg, rule, 0.75);
                b.center(r, title, 13., mix(fg, bg, 0.6));
            }
            x -= 9.;
        }
        if x > 105. && history.prior.is_some() {
            let label = if let Some(line) = history.difference {
                format!(
                    "{} {}",
                    self.tr("First change at line", "首个差异行"),
                    line + 1
                )
            } else {
                self.tr("Identical contents", "内容相同").to_owned()
            };
            let r = Rect::new(16., footer + 6., x - 25., 39.);
            b.label(
                r,
                &label,
                12.,
                if history.difference.is_some() {
                    self.theme.accent
                } else {
                    self.theme.muted
                },
            );
            self.hit(r, "history-first");
        } else if x > 35. {
            self.button(
                b,
                Rect::new(6., footer + 11., 27., 27.),
                "history-first",
                "scope",
                false,
            );
        }
        if history.confirming {
            self.confirm_version_delete(b, history);
        }
        self.overlay.dialog = Some(modal);
    }
}

impl Editor {
    fn wide_versions(&mut self, b: &mut Brush, history: &mut Browser) {
        use gpui::{fill, linear_color_stop, linear_gradient, rgb};
        let (width, height) = (self.screen.w, self.screen.h);
        b.w.paint_quad(fill(
            self.screen.gp(),
            linear_gradient(
                155.,
                linear_color_stop(rgb(0x858282), 0.),
                linear_color_stop(rgb(0x303032), 1.),
            ),
        ));
        self.hits.clear();
        self.hit(self.screen, "noop");
        let top = (height * 81. / 776.).round().clamp(46., 113.);
        let center = (width * 0.5 + 21.).round();
        let paper_width = (width * 500. / 1218.).round().min(812.);
        let paper = Rect::new(
            center - 18. - paper_width,
            top,
            paper_width,
            height - top - 72.,
        );
        let prior = Rect::new(center + 18., top, paper_width, paper.h);
        for i in (1..=history.items.len().saturating_sub(history.index + 1).min(6)).rev() {
            let f = i as f32 / 6.;
            let inset = paper_width * 0.25 * f;
            let card = Rect::new(
                prior.x + inset,
                top - (top - 11.) * f,
                prior.w - 2. * inset,
                prior.h,
            );
            b.shadow(card, 5., 21);
            b.round(card, 5., mix(0x525252, self.theme.bg, 0.09 + f * 0.37));
        }
        for (current, r) in [(true, paper), (false, prior)] {
            b.shadow(r, 6., 76);
            b.round(r, 5., self.theme.bg);
            for i in 0..3 {
                let x = r.x + 8. + i as f32 * 20.;
                let close = current && i == 0;
                let color = if close {
                    0xff625c
                } else {
                    mix(self.theme.bg, self.theme.fg, 0.22)
                };
                b.round(Rect::new(x, r.y + 5., 12., 12.), 6., color);
                if close {
                    self.hit(Rect::new(x - 2., r.y + 3., 16., 16.), "cancel");
                }
            }
            let heading = Rect::new(r.x + 61., r.y, r.w - 122., 22.);
            let title = if current {
                self.title()
            } else {
                storage::name(&history.path)
            };
            b.center(heading, &title, 13., self.theme.fg);
            self.hit(heading, "history-dates");
            let body = Rect::new(r.x, r.y + 22., r.w, r.h - 23.);
            if current {
                history
                    .current
                    .show(b, body, self, history.difference, history.source);
            } else if let Some(old) = history.prior.as_mut() {
                old.show(b, body, self, history.difference, history.source);
            } else if let Some(error) = &history.error {
                b.center(body.inset(18.), error, 13., self.theme.fg);
            }
        }
        let y = height - 51.5;
        let date = Rect::new(prior.x + 104., y, prior.w - 114., 30.);
        let label = &history.items[history.index].label;
        if self.hover == "history-dates" {
            b.round(date, 5., 0x656565);
        }
        b.center(date, label, 12., 0xffffff);
        self.hit(date, "history-dates");
        let current = Rect::new(paper.x + 10., y, paper.w - 115., 30.);
        let title = if self.hover == "history-first"
            && let Some(n) = history.difference
        {
            format!(
                "{} {}",
                self.tr("First change at line", "首个差异行"),
                n + 1
            )
        } else {
            self.tr("Current Document", "当前文稿").to_owned()
        };
        b.center(current, &title, 12., 0xffffff);
        self.hit(current, "history-first");
        let copy = b.w.modifiers().alt || self.doc.readonly || history.difference.is_none();
        let first = if copy { "secondary" } else { "accept" };
        let title = if copy {
            self.tr("Restore a Copy", "恢复副本")
        } else {
            self.tr("Restore", "恢复")
        };
        for (id, name, r, active) in [
            (
                "cancel",
                self.tr("Done", "完成"),
                Rect::new(paper.right() - 85., y, 84., 31.),
                true,
            ),
            (
                first,
                title,
                Rect::new(prior.x + 1., y, if copy { 108. } else { 84. }, 31.),
                history.prior.is_some(),
            ),
        ] {
            let color = if self.hover == id { 0x929292 } else { 0x797979 };
            b.round(r, 5., color);
            b.center(
                r.slide(if id == "cancel" { -0.5 } else { 0. }, 1.5),
                name,
                14.,
                if active { 0xffffff } else { 0xbbbbbb },
            );
            if active {
                self.hit(r, id);
            }
        }
        let nav_x = (prior.right() + 21.).min(width - 37.);
        for (id, icon, y, enabled) in [
            (
                "history-newer",
                "chevron.up",
                paper.bottom() - 90.5,
                history.index > 0,
            ),
            (
                "history-older",
                "chevron.down",
                paper.bottom() - 30.5,
                history.index + 1 < history.items.len(),
            ),
        ] {
            let r = Rect::new(nav_x, y, 30., 30.);
            b.round(
                r,
                5.,
                if self.hover == id {
                    0xb4b4b4
                } else if enabled {
                    0x9a9a9a
                } else {
                    0x8f8f8f
                },
            );
            b.icon(r, icon, 15., if enabled { 0xffffff } else { 0xb7b7b7 });
            if enabled {
                self.hit(r, id);
            }
        }
    }
}

impl Editor {
    fn confirm_version_delete(&mut self, b: &mut Brush, history: &Browser) {
        let width = (self.screen.w - 30.).min(398.);
        let r = Rect::new(
            (self.screen.w - width) * 0.5,
            (self.screen.h - 162.) * 0.5,
            width,
            162.,
        );
        b.alpha(self.screen, 0, 107);
        self.hits.clear();
        self.hit(self.screen, "noop");
        b.shadow(r, 14., 90);
        b.round(r, 14., self.theme.panel);
        let x = r.x + 20.;
        let title = self.tr("Delete this version?", "删除此历史版本？");
        b.bold(
            Rect::new(x, r.y + 15., r.w - 40., 24.),
            title,
            16.,
            self.theme.fg,
        );
        b.label(
            Rect::new(x, r.y + 43., r.w - 40., 21.),
            &history.items[history.index].label,
            13.,
            self.theme.fg,
        );
        b.label(
            Rect::new(x, r.y + 65., r.w - 40., 21.),
            self.tr("This cannot be undone.", "此操作无法撤销，当前文稿将保留。"),
            12.,
            self.theme.muted,
        );
        let cancel = Rect::new(r.right() - 208., r.bottom() - 48., 88., 28.);
        self.text_button(b, cancel, "history-keep", self.tr("Cancel", "取消"), false);
        let delete = cancel.slide(99., 0.);
        b.round(
            delete,
            6.,
            if self.hover == "history-confirm-delete" {
                0xc32a2a
            } else {
                0xdd3831
            },
        );
        b.center(delete, self.tr("Delete", "删除"), 13., 0xffffff);
        self.hit(delete, "history-confirm-delete");
    }
}
