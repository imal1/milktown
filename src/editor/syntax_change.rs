use super::*;

/// Keep open documents on their current syntax until the user applies the
/// changes. Saving another setting in an editor must not overwrite the new
/// global defaults with its older, per-window values.
#[derive(Default)]
pub(super) struct PendingSyntax {
    values: Vec<(&'static str, String, String)>,
    closed: bool,
}

impl PendingSyntax {
    pub(super) fn receive(&mut self, previous: &Prefs, current: &mut Prefs) {
        let mut values = Vec::new();
        for key in [
            "strict",
            "remap",
            "autoLinks",
            "math",
            "sub",
            "sup",
            "highlight",
            "alerts",
            "diagrams",
            "latexDelimiters",
            "codeMath",
            "legacyMath",
            "emoji",
            "headingStyle",
            "orderedStyle",
            "bullet",
        ] {
            let old = previous.get(key);
            if old != current.get(key) {
                values.push((key, old.to_owned(), current.get(key).to_owned()));
                current.set(key, old);
            }
        }
        if values != self.values {
            self.closed = false;
        }
        self.values = values;
    }
    pub(super) fn merged(&mut self, prefs: &Prefs) -> Prefs {
        let mut next = prefs.clone();
        self.values.retain(|(key, live, requested)| {
            let pending = prefs.get(key) == *live;
            if pending {
                next.set(key, requested);
            }
            pending
        });
        next
    }
    pub(super) fn apply(&mut self, prefs: &mut Prefs) {
        for (key, _, value) in self.values.drain(..) {
            prefs.set(key, value)
        }
        self.closed = false;
    }
    pub(super) fn visible(&self) -> bool {
        !self.closed && !self.values.is_empty()
    }
}

impl Editor {
    pub(super) fn syntax_action(&mut self, action: &str) {
        match action {
            "dismiss" => self.pending_syntax.closed = true,
            "apply" if !self.pending_syntax.values.is_empty() => {
                self.pending_syntax.apply(&mut self.prefs);
                self.doc.apply_markdown(&self.prefs);
                self.overlay.math_override = None;
                self.stats_version.0 = u64::MAX;
                self.side.refresh = true;
                self.layout_dirty = true;
                self.need_caret = true;
                self.menu_state = 0;
            }
            _ => {}
        }
    }
    pub(super) fn syntax_notice(&mut self, b: &mut Brush, left: f32, y: f32) {
        let w = self.screen.w - left;
        let area = Rect::new(left, y, w, 39.);
        let compact = w < 493.;
        let t = &self.theme;
        let (fg, bg) = (t.fg, t.bg);
        b.shadow(area, 0., 12);
        b.fill(area, bg);
        b.fill(Rect::new(left, y + 38., w, 1.), mix(bg, fg, 0.21));
        let start = if compact { 8. } else { 35. };
        b.icon(Rect::new(left + start, y + 7., 24., 24.), "bell", 17., fg);
        let message = if compact {
            self.tr("Settings changed", "设置已修改")
        } else {
            self.tr(
                "Some settings will only apply after a reload",
                "重新载入后，部分设置才会生效",
            )
        };
        let x = left + start + 44.;
        let width = if compact { 107. } else { 135. };
        b.label(
            Rect::new(x, y + 6., (left + w - x - width - 4.).max(0.), 24.),
            message,
            14.65,
            fg,
        );
        self.hit(area, "noop");
        for (id, label, x, span) in [
            (
                "syntax:apply",
                self.tr("Reload", "重新载入"),
                left + w - width,
                62.,
            ),
            (
                "syntax:dismiss",
                self.tr("Close", "关闭"),
                left + w - width + 64.,
                if compact { 41. } else { 56. },
            ),
        ] {
            let r = Rect::new(x, y + 5., span, 25.);
            if id == "syntax:apply" || self.hover == id {
                b.round(
                    r,
                    4.,
                    mix(bg, fg, if self.hover == id { 0.21 } else { 0.135 }),
                )
            }
            b.center(
                r,
                label,
                if id == "syntax:dismiss" { 12.5 } else { 13. },
                fg,
            );
            self.hit(r, id);
        }
    }
}
