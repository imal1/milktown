//! The native text canvas has no DOM. Inspect its actual projected row and
//! compare it with a matching element from the offscreen CSS measurement page.
use super::*;

#[derive(Default)]
pub(super) struct Inspector {
    pub visible: bool,
    pub preview: String,
    pub metrics: Value,
    theme: String,
    styles: bool,
    target: Option<String>,
}
impl Inspector {
    pub fn refresh(&mut self, theme: &str) {
        if self.theme != theme {
            self.preview.clear();
            self.theme = theme.to_owned();
        }
        self.metrics = Value::Null;
    }
}

// Do not load resources or run a script from the rule editor. This is a
// temporary overlay for scalar layout, colors, alignment and fonts.
fn preview_css(s: &str) -> bool {
    let s = s.trim();
    s.is_empty()
        || (s.len() <= 8192
            && s.ends_with('}')
            && s.chars().all(|c| {
                c.is_alphanumeric() || c.is_whitespace() || "#.,-_:'\"!%;{}>+*".contains(c)
            })
            && s.split_terminator('}').all(|block| {
                block.split_once('{').is_some_and(|(sel, props)| {
                    !sel.trim().is_empty()
                        && !props.contains('{')
                        && props.split(';').filter(|p| !p.trim().is_empty()).all(|p| {
                            p.split_once(':').is_some_and(|(name, value)| {
                                !name.trim().is_empty()
                                    && !value.trim().is_empty()
                                    && name
                                        .trim()
                                        .chars()
                                        .all(|c| c.is_ascii_alphabetic() || c == '-')
                            })
                        })
                })
            }))
}
fn selector(s: &str) -> String {
    match s {
        "#write" | "html" | "body" | "#typora-sidebar" => s.into(),
        _ if s.starts_with("#write ") => s.into(),
        _ => format!("#write {s}"),
    }
}
fn property(key: &str, value: &Value) -> String {
    if key.ends_with("color")
        && let Some(n) = value.as_u64()
    {
        return format!("#{n:06x}");
    }
    if let Some(n) = value.as_f64() {
        return format!("{}px", (n * 100.).round() / 100.);
    }
    value.as_str().unwrap_or("—").to_owned()
}
impl Editor {
    fn inspected_selector(&self) -> &str {
        if let Some(key) = &self.inspector.target {
            return key;
        }
        let p = self.doc.cursor();
        let index = self.doc.line(p);
        let line = &self.doc.index.lines[index];
        if self.modes.source {
            return "#write pre";
        }
        if let Some(row) = self.page.row_at(p).filter(|r| r.range().contains(&p))
            && let Some(span) = row
                .projection
                .spans
                .iter()
                .find(|s| s.src.contains(&(p - row.base)))
        {
            for (flag, key) in [
                (markdown::INLINE_CODE, "#write code"),
                (markdown::LINK, "#write a"),
                (markdown::MARK, "#write mark"),
            ] {
                if span.flags & flag != 0 {
                    return key;
                }
            }
        }
        match line.kind {
            Kind::Heading(n) => ["h1", "h2", "h3", "h4", "h5", "h6"][(n as usize).clamp(1, 6) - 1],
            Kind::Quote | Kind::Alert(_) => "#write blockquote",
            Kind::Item => {
                let prefix = line.list();
                if prefix
                    .as_ref()
                    .and_then(|p| p.task)
                    .and_then(|i| line.raw.as_bytes().get(i))
                    .is_some_and(|c| c.eq_ignore_ascii_case(&b'x'))
                {
                    ".task-list-done"
                } else if prefix.is_some_and(|p| p.number.is_some()) {
                    "ol"
                } else {
                    "ul"
                }
            }
            Kind::Table
                if self
                    .doc
                    .index
                    .lines
                    .get(index + 1)
                    .is_some_and(|l| l.kind == Kind::Delimiter) =>
            {
                "th"
            }
            Kind::Table | Kind::Delimiter => "td",
            Kind::Rule => "#write hr",
            Kind::Code(_) | Kind::FenceStart(_) | Kind::FenceEnd | Kind::Meta => "#write pre",
            _ => "#write p",
        }
    }
    fn metrics_text(&self) -> String {
        let (d, p) = (&self.doc, self.doc.cursor());
        let i = d.line(p);
        let line = &d.index.lines[i];
        let col = d.to_utf16(p) - d.to_utf16(line.start);
        let mut s = format!(
            "{}  ·  {}:{}  ·  UTF-8 {}..{}  ·  UTF-16 +{}",
            self.theme.name,
            i + 1,
            col + 1,
            line.start,
            line.end(),
            col
        );
        if let Some(row) = self.page.row_at(p).filter(|r| r.logical == i) {
            let r = row.rect;
            let shaped = &row.line;
            let count: usize = shaped.runs.iter().map(|r| r.glyphs.len()).sum();
            s.push_str(&format!("\nGPUI  x {:.1}  y {:.1}  ·  {:.1} × {:.1} pt\n{} {:.1} pt  ·  {} {:.1} / {:.1} pt\n{} {}  ·  {} {}  ·  {} {:?}",
                r.x,r.y,f32::from(shaped.width),r.h,
                self.tr("Font","字号"),f32::from(shaped.font_size),self.tr("Ascent / descent","上伸 / 下伸"),f32::from(shaped.ascent),f32::from(shaped.descent),
                self.tr("Glyphs","字形"),count,self.tr("Runs","字形串"),shaped.runs.len(),self.tr("Row","行范围"),row.range()));
        }
        s
    }
    fn css_text(&self) -> String {
        let key = self.inspected_selector();
        let Some(map) = self.inspector.metrics[key].as_object() else {
            return String::new();
        };
        let rules = map
            .iter()
            .map(|(k, v)| format!("  {k}: {};", property(k, v)))
            .collect::<Vec<_>>()
            .join("\n");
        format!("{} {{\n{rules}\n}}", selector(key))
    }
    pub(super) fn hide_inspector(&mut self, w: &Window, cx: &mut Context<Self>) {
        if let Some(id) = self.css_job.take() {
            mac::forget(id);
        }
        let was_preview = !self.inspector.preview.is_empty();
        self.inspector = Inspector::default();
        if was_preview {
            self.refresh_theme(w, cx);
        }
        self.css_width = 0.;
        self.need_caret = true;
        self.layout_dirty = true;
        cx.notify();
    }
    pub(super) fn preview_rule(&mut self, rule: &str, w: &Window, cx: &mut Context<Self>) {
        if !self.inspector.visible {
            return;
        }
        if !preview_css(rule) {
            self.notify(self.tr(
                "Use simple CSS selectors and scalar values, such as h1 {color: #127ac6}",
                "请输入简短的 CSS 规则，例如 h1 {color: #127ac6}",
            ));
            return;
        }
        self.inspector.preview = rule.trim().into();
        self.inspector.styles = true;
        self.refresh_theme(w, cx);
        self.need_caret = true;
        cx.notify();
    }

    pub(super) fn inspect_command(&mut self, id: &str, w: &mut Window, cx: &mut Context<Self>) {
        match id {
            "devtools" if self.inspector.visible => self.hide_inspector(w, cx),
            "devtools" | "inspect-element" => {
                self.inspector.visible = true;
                self.inspector.target = None;
                self.inspector.theme = self.theme.name.clone();
                self.need_caret = true;
                self.css_width = 0.;
            }
            _ if !self.inspector.visible => (),
            "inspect-metrics" => self.inspector.styles = false,
            "inspect-styles" => self.inspector.styles = true,
            "inspect-reload" => self.refresh_theme(w, cx),
            "inspect-choose" => {
                let mut auto = Choice::new(
                    "inspect-auto",
                    self.tr("Follow insertion point", "跟随插入点"),
                    "scope",
                );
                auto.checked = self.inspector.target.is_none();
                let mut options = vec![auto, Choice::separator()];
                if let Some(map) = self.inspector.metrics.as_object() {
                    for key in map.keys().filter(|k| map[*k].is_object()) {
                        let mut entry =
                            Choice::new(&format!("inspect-selector:{key}"), &selector(key), "");
                        entry.checked = self.inspector.target.as_ref() == Some(key);
                        options.push(entry);
                    }
                }
                self.popup(options, self.mouse);
            }
            "inspect-auto" => self.inspector.target = None,
            _ if id.starts_with("inspect-selector:") => {
                let key = &id["inspect-selector:".len()..];
                if self.inspector.metrics[key].is_object() {
                    self.inspector.target = Some(key.to_owned());
                    self.inspector.styles = true;
                }
            }
            "inspect-copy" => {
                let text = if self.inspector.styles {
                    self.css_text()
                } else {
                    self.metrics_text()
                };
                if !text.is_empty() {
                    mac::clipboard(&text, None);
                    self.notify(self.tr("Copied", "已复制"));
                }
            }
            "inspect-rule" => {
                let mut sample = self.inspector.preview.clone();
                if sample.is_empty() {
                    sample = format!(
                        "{} {{ color: #{:06x}; }}",
                        selector(self.inspected_selector()),
                        self.theme.accent
                    );
                }
                self.prompt(
                    "inspect-rule",
                    self.tr("Preview CSS", "预览 CSS"),
                    self.tr(
                        "Only in this window. Close Developer Tools to reset.",
                        "仅在当前窗口预览，关闭开发者工具后还原。",
                    ),
                    &[("CSS", &sample)],
                    self.tr("Apply", "应用"),
                    self.tr("Reset", "还原"),
                );
            }
            _ => (),
        }
        cx.notify();
    }
    pub(super) fn inspector_ui(&mut self, b: &mut Brush, area: Rect) {
        let (bg, fg, muted, accent) = (
            self.theme.panel,
            self.theme.fg,
            self.theme.muted,
            self.theme.focus,
        );
        let rule = mix(bg, fg, 0.17);
        let mono = gpui::font("Menlo");
        let (x, y, width) = (area.x, area.y, area.w);
        let styles = self.inspector.styles;
        let narrow = width < 440.;
        if let Some(row) = self.page.row_at(self.doc.cursor()) {
            let r = row
                .rect
                .slide(self.view.x - self.scroll_x, self.view.y - self.scroll);
            b.clip(self.view, |b| {
                b.alpha(r, accent, 21);
                b.fill(Rect::new(r.x - 2., r.y, 2., r.h), accent);
            });
        }
        b.fill(area, bg);
        b.fill(Rect::new(x, y, width, 0.75), rule);
        self.hit(area, "noop");
        b.clip(area, |b| {
            for (i, (id, en, zh)) in [
                ("inspect-metrics", "Layout", "布局"),
                ("inspect-styles", "Styles", "样式"),
            ]
            .into_iter()
            .enumerate()
            {
                let w = if narrow { 48. } else { 64. };
                let active = styles == (i == 1);
                let r = Rect::new(x + 4. + i as f32 * w, y, w, 31.);
                if self.hover == id {
                    b.round(r.inset(3.), 4., mix(bg, fg, 0.06));
                }
                if active {
                    b.fill(Rect::new(r.x + 4., r.bottom() - 2., r.w - 8., 2.), accent);
                }
                b.center(r, self.tr(en, zh), 12., if active { accent } else { fg });
                self.hit(r, id);
            }
            let actions = [
                ("devtools", "xmark"),
                ("inspect-copy", "doc.on.doc"),
                ("inspect-rule", "pencil"),
                ("inspect-reload", "arrow.clockwise"),
                ("themes", "folder"),
            ];
            let count = if width < 300. { 3 } else { actions.len() };
            for (i, (id, icon)) in actions[..count].iter().enumerate() {
                let r = Rect::new(area.right() - 6. - (i + 1) as f32 * 29., y + 3., 27., 25.);
                self.button(
                    b,
                    r,
                    id,
                    icon,
                    *id == "inspect-rule" && !self.inspector.preview.is_empty(),
                );
            }
            b.fill(Rect::new(x, y + 31., width, 0.6), rule);
            let choose = Rect::new(x + 9., y + 35., (width - 18.).min(304.), 21.);
            let sel = selector(self.inspected_selector());
            if self.hover == "inspect-choose" {
                b.round(choose, 4., mix(bg, fg, 0.06));
            }
            b.icon(
                Rect::new(choose.x, choose.y, 17., choose.h),
                "chevron.up.chevron.down",
                10.,
                muted,
            );
            b.label_face(
                Rect::new(choose.x + 21., choose.y, choose.w - 22., choose.h),
                &sel,
                12.,
                accent,
                mono.clone(),
                0,
            );
            self.hit(choose, "inspect-choose");
            if !narrow {
                let label = if self.inspector.preview.is_empty() {
                    self.theme.name.to_owned()
                } else {
                    format!("{}  ·  {}", self.theme.name, self.tr("Preview", "预览"))
                };
                b.label_with(
                    Rect::new(
                        choose.right(),
                        choose.y,
                        area.right() - choose.right() - 14.,
                        choose.h,
                    ),
                    &label,
                    11.,
                    muted,
                    false,
                    2,
                );
            }
            if !styles {
                for (i, text) in self.metrics_text().lines().enumerate() {
                    b.label_face(
                        Rect::new(x + 14., y + 60. + i as f32 * 22., width - 26., 21.),
                        text,
                        11.5,
                        fg,
                        mono.clone(),
                        0,
                    );
                }
            } else {
                let key = self.inspected_selector();
                let columns = (width / 282.).floor().clamp(1., 4.) as usize;
                let gap = (width - 16.) / columns as f32;
                let Some(map) = self.inspector.metrics[key].as_object() else {
                    b.label(
                        Rect::new(x + 14., y + 61., width - 28., 21.),
                        self.tr("Measuring styles…", "正在计算样式…"),
                        12.,
                        muted,
                    );
                    return;
                };
                for (i, label) in [
                    "font-family",
                    "font-size",
                    "line-height",
                    "color",
                    "font-weight",
                    "text-align",
                    "font-style",
                    "background-color",
                    "margin-top",
                    "margin-bottom",
                    "padding-left",
                    "max-width",
                    "border-bottom-width",
                    "border-bottom-color",
                    "padding-top",
                    "text-transform",
                ]
                .iter()
                .take(columns * 4)
                .enumerate()
                {
                    let x = x + 14. + (i / 4) as f32 * gap;
                    let y = y + 60. + (i % 4) as f32 * 22.;
                    let label_w = (gap * 0.49).min(133.);
                    b.label_face(
                        Rect::new(x, y, label_w, 21.),
                        label,
                        11.,
                        muted,
                        mono.clone(),
                        0,
                    );
                    let value = map.get(*label);
                    let mut dx = label_w;
                    if label.ends_with("color")
                        && let Some(col) = value.and_then(Value::as_u64)
                    {
                        b.stroke(
                            Rect::new(x + dx, y + 5., 12., 12.),
                            3.,
                            col as u32,
                            rule,
                            0.75,
                        );
                        dx += 17.;
                    }
                    b.label_face(
                        Rect::new(x + dx, y, gap - dx - 10., 21.),
                        &value
                            .map(|v| property(label, v))
                            .unwrap_or_else(|| "—".into()),
                        11.,
                        fg,
                        mono.clone(),
                        0,
                    );
                }
            }
        });
    }
}
