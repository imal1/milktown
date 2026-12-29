use super::*;
use crate::markdown::{IMAGE, LINK};

impl EntityInputHandler for Editor {
    fn text_for_range(
        &mut self,
        r: Range<usize>,
        actual: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        if self.file_list_focused() {
            *actual = Some(0..0);
            return Some(String::new());
        }
        let d = self.active();
        let r = d.byte_range(r);
        *actual = Some(d.utf16_range(r.clone()));
        Some(d.slice(r))
    }
    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        if self.file_list_focused() {
            return Some(UTF16Selection {
                range: 0..0,
                reversed: false,
            });
        }
        let d = self.active();
        Some(UTF16Selection {
            range: d.utf16_range(d.sel.range()),
            reversed: d.sel.head < d.sel.anchor,
        })
    }
    fn set_selected_text_range(&mut self, r: Range<usize>, w: &mut Window, cx: &mut Context<Self>) {
        if self.comparing() || self.file_list_focused() {
            return;
        }
        let d = self.active_mut();
        let selection = d.byte_range(r);
        if selection != d.sel.range() {
            d.select(selection);
            self.changed(false, w, cx)
        }
    }
    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        if self.file_list_focused() {
            return Some(0);
        }
        Some(self.active().to_utf16(self.active().len()))
    }
    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        let d = self.active();
        d.marked.clone().map(|r| d.utf16_range(r))
    }
    fn unmark_text(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.comparing() {
            return;
        }
        self.active_mut().unmark();
        self.changed(true, w, cx)
    }
    fn replace_text_in_range(
        &mut self,
        r: Option<Range<usize>>,
        s: &str,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.commit(r, s, w, cx)
    }
    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        s: &str,
        selected: Option<Range<usize>>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.file_list_focused() && !s.is_empty() {
            self.side.search = true;
            self.set_field(SIDE, "");
            self.select_field(SIDE);
        }
        if self.input_blocked() {
            return;
        }
        let rich = self.field.is_none() && !self.modes.source;
        let doc = self.active_mut();
        let r = range.map(|r| doc.byte_range(r));
        let multi = rich
            && doc.marked.is_none()
            && Table::compose_cells(
                doc,
                r.clone().unwrap_or_else(|| doc.sel.range()),
                s,
                selected.clone(),
            );
        if !multi {
            doc.compose(r, s, selected);
        }
        self.preferred = None;
        self.changed(true, w, cx)
    }
    fn bounds_for_range(
        &mut self,
        r: Range<usize>,
        _: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let (page, x, y) = self.active_page();
        page.selected_rects(self.active().byte_range(r))
            .first()
            .map(|r| r.slide(x, y).gp())
    }
    fn selection_bounds_for_range(
        &mut self,
        r: Range<usize>,
        _: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Vec<Bounds<Pixels>> {
        let (page, x, y) = self.active_page();
        page.selected_rects(self.active().byte_range(r))
            .into_iter()
            .map(|r| r.slide(x, y).gp())
            .collect()
    }
    fn character_index_for_point(
        &mut self,
        p: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        let (page, x, y) = self.active_page();
        let d = self.active();
        let offset = page.hit(f32::from(p.x) - x, f32::from(p.y) - y);
        Some(d.to_utf16(offset))
    }
}
impl Editor {
    pub(super) fn input_blocked(&self) -> bool {
        self.active().readonly
            || self.file_list_focused()
            || self.field.is_none()
                && (self.plain_compare.is_some() || self.overlay.dialog.is_some() || self.settings)
    }
    pub(super) fn literal_context(&self) -> bool {
        let p = self.doc.cursor();
        let line = &self.doc.index.lines[self.doc.line(p)];
        let local = p.saturating_sub(line.start);
        if line.kind.fenced() || matches!(line.kind, Kind::Html | Kind::MathSingle | Kind::Image(_))
        {
            return true;
        }
        line.marks.iter().any(|m| {
            let literal = m.flags & (markdown::INLINE_CODE | markdown::MATH | markdown::HTML) != 0;
            let address = m.flags & (LINK | IMAGE) != 0 && local > m.inner.end;
            (literal || address) && m.outer.contains(&local)
        })
    }
    pub fn commit(
        &mut self,
        r: Option<Range<usize>>,
        s: &str,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.file_list_focused() && !s.is_empty() {
            self.side.search = true;
            self.set_field(SIDE, "");
            self.select_field(SIDE);
        }
        if self.input_blocked() {
            return;
        }
        self.overlay.popup = None;
        self.overlay.stats = false;
        self.preferred = None;
        self.side.keyboard = false;
        let start = self.active().revision;
        let ordinary = self.field.is_none()
            && r.is_none()
            && self.doc.marked.is_none()
            && !self.modes.source
            && !self.literal_context();
        if self.field.is_none() && !self.modes.source && self.doc.marked.is_none() {
            let selection = r
                .clone()
                .map_or_else(|| self.doc.sel.range(), |r| self.doc.byte_range(r));
            if Table::replace_range(&mut self.doc, selection, s) {
                self.changed(start != self.doc.revision, w, cx);
                return;
            }
        }
        if ordinary && s == "|" {
            let line = &self.doc.index.lines[self.doc.line(self.doc.cursor())];
            if line.kind == Kind::Table
                && line.raw[..self.doc.cursor().min(line.end()) - line.start]
                    .chars()
                    .rev()
                    .take_while(|c| *c == '\\')
                    .count()
                    .is_multiple_of(2)
            {
                self.doc.input(None, "\\|");
                self.changed(true, w, cx);
                return;
            }
        }
        // At the start of a list, space commits the bullet in place of the closing star.
        if ordinary && s == " " && self.prefs.on("pairMarkdown") && self.doc.sel.empty() {
            let caret = self.doc.cursor();
            let row = &self.doc.index.lines[self.doc.line(caret)];
            let pos = caret - row.start;
            if pos > 0
                && row.raw.get(pos - 1..pos + 1) == Some("**")
                && row.raw[..pos - 1].trim().is_empty()
            {
                self.doc.replace(caret..caret + 1, " ");
                self.changed(true, w, cx);
                return;
            }
        }
        let smart = self.prefs.get("smartMode") == "Input";
        if ordinary
            && self.prefs.auto_pair(s)
            && self.doc.pair(s, smart && self.prefs.on("smartQuotes"))
        {
            self.changed(start != self.doc.revision, w, cx);
            return;
        }
        if ordinary && self.doc.sel.empty() {
            let p = self.doc.cursor();
            let prev = self.doc.slice(self.doc.step(p, false, false)..p);
            if self.prefs.on("autocorrect") || self.prefs.on("textReplacement") {
                let word = self.doc.word(self.doc.step(p, false, false));
                if word.end == p
                    && !word.is_empty()
                    && matches!(s, " " | "," | "." | "!" | "?" | ";" | ":")
                {
                    let written = self.doc.slice(word.clone());
                    if written.chars().any(char::is_alphabetic)&&let Some(sub)=mac::call("substitute",json!({"word":written,"textReplacement":self.prefs.on("textReplacement"),"autocorrect":self.prefs.on("autocorrect"),"tag":self.spelling.tag()})).as_str()&&sub!=written{
                        self.doc.replace(word,&format!("{sub}{s}"));
                        self.changed(true,w,cx);return
                    }
                }
            }
            if smart && self.prefs.on("smartQuotes") && matches!(s, "\"" | "'") {
                let opening = prev.is_empty()
                    || prev.chars().all(char::is_whitespace)
                    || "([<{—".contains(&prev);
                let s = match (s, opening) {
                    ("\"", true) => "“",
                    ("\"", false) => "”",
                    (_, true) => "‘",
                    _ => "’",
                };
                self.doc.input(None, s);
                self.changed(true, w, cx);
                return;
            }
            if smart && self.prefs.on("smartDash") {
                if s == "-"
                    && prev == "-"
                    && p > self.doc.current().start + 1
                    && !self
                        .doc
                        .slice(self.doc.current().start..p)
                        .trim_matches(['-', ' ', '\t'])
                        .is_empty()
                {
                    self.doc.replace(p - 1..p, "—");
                    self.changed(true, w, cx);
                    return;
                }
                if s == "." && p >= 2 && self.doc.slice(p - 2..p) == ".." {
                    self.doc.replace(p - 2..p, "…");
                    self.changed(true, w, cx);
                    return;
                }
            }
            if !self.prefs.on("strict") && s == " " && prev == "＃" {
                let range = self.doc.current();
                let before = self.doc.slice(range.start..p);
                if before.chars().all(|c| c == '＃') && before.chars().count() <= 6 {
                    self.doc.replace(
                        range.start..p,
                        &format!("{} ", "#".repeat(before.chars().count())),
                    );
                    self.changed(true, w, cx);
                    return;
                }
            }
        }
        let field = self.field.is_some();
        let d = self.active_mut();
        let r = r.map(|r| d.byte_range(r));
        if field && s.contains(['\r', '\n']) {
            d.input(r, &s.replace(['\r', '\n'], " "))
        } else {
            d.input(r, s)
        }
        self.changed(start != self.active().revision, w, cx);
        if ordinary && self.prefs.on("emoji") && self.prefs.on("emojiComplete") {
            self.emoji_completion(false)
        }
    }
    pub(super) fn move_cursor(&mut self, id: &str) -> bool {
        let (id, extend) = id
            .strip_prefix("extend-")
            .map_or((id, false), |s| (s, true));
        let d = self.active();
        let p = d.cursor();
        let (page, _, _) = self.active_page();
        let cur = page.caret(p);
        let x = self.preferred.unwrap_or(cur.x);
        let styled = self.field.is_none() && !self.modes.source;
        let mut upstream = matches!(id, "end" | "right" | "word-right");
        let mut missing = None;
        if styled
            && !extend
            && d.sel.empty()
            && !d.readonly
            && matches!(id, "left" | "right" | "word-left" | "word-right")
            && let Some(cols) = page.active_table.as_ref().map(|(_, widths)| widths.len())
            && Table::move_missing(&mut self.doc, id.ends_with("right"), cols)
        {
            self.preferred = None;
            return true;
        }
        let d = self.active();
        let (page, _, _) = self.active_page();
        let next = match id {
            "left" | "right" | "word-left" | "word-right" => {
                let right = id.ends_with("right");
                let mut next = if !extend && !d.sel.empty() && !id.starts_with("word-") {
                    if right {
                        d.sel.range().end
                    } else {
                        d.sel.range().start
                    }
                } else if self.field.is_none()
                    && !self.modes.source
                    && let Some(adjacent) = Table::edge(d, right)
                {
                    adjacent
                } else if styled
                    && !right
                    && p == page.content_position(d, d.current().start)
                    && p != d.current().start
                {
                    if d.current().start == 0 {
                        p
                    } else {
                        d.step(d.current().start, false, false)
                    }
                } else {
                    d.step(p, right, id.starts_with("word-"))
                };
                if styled
                    && !extend
                    && crate::layout::is_block_separator(&d.index.lines, d.line(next))
                {
                    next = d.step(next, right, false);
                }
                next
            }
            "up" | "down" => {
                if self.field.is_some() {
                    return false;
                }
                let hit = page.vertical(p, x, id == "down");
                upstream = hit.1;
                if styled && !extend && !d.readonly && d.line(hit.0) != d.line(p) {
                    missing = page.missing_in_row(d.line(hit.0), x);
                }
                hit.0
            }
            "home" => page
                .row_at(p)
                .map_or(d.current().start, |r| r.range().start),
            "end" => page
                .row_at(p)
                .map_or(d.current().end, |r| r.offset(r.rect.right() + 1.)),
            "top-doc" => 0,
            "bottom-doc" => d.len(),
            "pageup" | "pagedown" => page.hit(
                x,
                cur.y + (if id == "pageup" { -1. } else { 1. }) * (self.view.h - 40.),
            ),
            _ => return false,
        };
        let next = if styled && !extend {
            page.content_position(d, next)
        } else {
            next
        };
        self.preferred = matches!(id, "up" | "down").then_some(x);
        if let Some((end, column)) = missing {
            self.doc.to(end, false);
            self.doc.missing_cell = Some(column);
            upstream = false;
        } else if !(styled
            && !extend
            && self.doc.missing_cell.is_some()
            && matches!(id, "home" | "end"))
        {
            self.active_mut().to(next, extend);
        }
        self.active_mut().upstream = upstream;
        true
    }
    pub(super) fn zoom(&mut self, v: f32) {
        self.anchor_scroll();
        self.modes.zoom = v.clamp(0.5, 3.);
        self.layout_dirty = true;
        self.menu_state = 0;
    }
    pub(super) fn anchor_scroll(&mut self) {
        let pos = self.doc.cursor();
        let y = self.page.caret(pos).y - self.scroll;
        self.selection_to_restore = if y >= 0. && y < self.view.h {
            Some((pos, y))
        } else {
            let p = self.page.hit(0., self.scroll + 5.);
            Some((p, self.page.caret(p).y - self.scroll))
        };
    }
    pub(super) fn hit_id(&self, x: f32, y: f32) -> String {
        self.hits
            .iter()
            .rev()
            .find(|h| h.r.contains(x, y))
            .map_or_else(String::new, |h| h.id.clone())
    }
    pub(super) fn mouse_offset(&self, x: f32, y: f32) -> usize {
        self.mouse_position(x, y).0
    }
    fn mouse_position(&self, x: f32, y: f32) -> (usize, bool) {
        let (page, ox, oy) = self.active_page();
        let (pos, upstream) = page.hit_position(x - ox, y - oy);
        (self.active().bound(pos), upstream)
    }
    pub(super) fn local_link(&self, p: usize) -> Option<String> {
        let line = &self.doc.index.lines[self.doc.line(p)];
        let i = self
            .doc
            .bound(p)
            .saturating_sub(line.start)
            .min(line.raw.len());
        for m in &line.marks {
            if m.flags & (LINK | IMAGE) != 0 && m.outer.start <= i && i <= m.outer.end {
                return Some(m.value.clone());
            }
            if m.flags & markdown::FOOT != 0 && m.outer.contains(&i) {
                return Some(format!("#^{}", m.value));
            }
        }
        let before = &line.raw[..i.min(line.raw.len())];
        if let Some((_, tag)) = before.rsplit_once('[')
            && !tag.contains(']')
        {
            let (_, tail) = line.raw[i..].split_once(']')?;
            if let Some((id, _)) = tail.strip_prefix('[').and_then(|s| s.split_once(']')) {
                return self.doc.index.resolve_ref(id).map(str::to_owned);
            }
        }
        None
    }
    /// Activate the deepest panel under the pointer. Crossing the highlighted
    /// ancestor row on the way to its submenu must not dismiss the submenu.
    fn popup_target(&mut self, x: f32, y: f32, id: &str, activate: bool) -> bool {
        let mut depth = 0;
        let Some(mut pop) = self.overlay.popup.as_ref() else {
            return false;
        };
        while !pop.rect.contains(x, y) {
            let Some(parent) = pop.parent.as_deref() else {
                if let Some(active) = self.overlay.popup.as_mut() {
                    active.open_after = None;
                }
                return false;
            };
            depth += 1;
            pop = parent;
        }
        if depth > 0 && !activate && (pop.items[pop.hot].id == id || id == "noop") {
            return true;
        }
        for _ in 0..depth {
            self.popup_back();
        }
        let pop = self.overlay.popup.as_mut().unwrap();
        pop.keyboard = false;
        let Some(i) = pop.items.iter().position(|it| it.id == id && it.enabled) else {
            pop.open_after = None;
            return true;
        };
        if pop.hot != i {
            pop.open_after = None;
        }
        pop.hot = i;
        if !activate && Self::has_submenu(id) {
            pop.open_after
                .get_or_insert_with(|| Instant::now() + Duration::from_millis(190));
        }
        true
    }
    pub(super) fn mouse_down(
        &mut self,
        e: &MouseDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (x, y) = (f32::from(e.position.x), f32::from(e.position.y));
        self.mouse = (x, y);
        self.reset_blink();
        w.focus(&self.focus, cx);
        cx.notify();
        if self.overlay.dialog.is_none()
            && let Some(view) = self.plain_compare.as_mut()
        {
            if e.button == MouseButton::Left && !view.contains(x, y) {
                if e.click_count == 2 {
                    w.zoom_window()
                } else {
                    w.start_window_move()
                }
            } else if e.button == MouseButton::Left && e.click_count == 2 {
                if let Some(pos) = view.text_at(x, y)
                    && self.close_plain_compare(w)
                {
                    // Discard the old scroll anchor left by source mode or zoom.
                    self.selection_to_restore = None;
                    self.preferred = None;
                    self.doc.to(pos, false);
                    self.changed(false, w, cx);
                }
            } else if e.button == MouseButton::Left && view.select_source(x, y, false) {
                view.hover(None);
                self.drag = Some("plain-select".into());
            }
            return;
        }
        let mut id = self.hit_id(x, y);
        if self
            .overlay
            .dialog
            .as_ref()
            .is_some_and(|d| d.history.is_some())
            && id == "accept"
            && e.modifiers.alt
        {
            id = "secondary".into();
        }
        self.preferred = None;
        if self.overlay.popup.is_some() {
            let inside = self.popup_target(x, y, &id, true);
            if inside && Self::has_submenu(&id) && self.open_submenu(false, w) {
                return;
            }
            self.overlay.popup = None;
            if !inside || id == "-" || id.is_empty() {
                return;
            }
            self.command(&id, w, cx);
            return;
        }
        if self.field == Some(LANGUAGE)
            && !id.starts_with("syntax:")
            && id != format!("field:{LANGUAGE}")
            && id != "language"
        {
            self.finish_language(None, w, cx);
            self.ensure_page(w);
        }
        if self.overlay.stats && !id.starts_with("unit:") {
            self.overlay.stats = false;
            return;
        }
        if self.side.open
            && self.overlay.dialog.is_none()
            && !self.overlay.quick
            && (e.button == MouseButton::Right || e.modifiers.control)
            && x < self.side.width
            && y >= 27.
        {
            self.side_menu(&id, cx);
            return;
        }
        if (e.button == MouseButton::Right || e.modifiers.control)
            && let Some(target) = id
                .strip_prefix("goto:")
                .and_then(|v| v.parse::<usize>().ok())
            && self.view.contains(x, y)
        {
            self.field = None;
            self.side.pending_keys.clear();
            self.side.keyboard = false;
            self.doc.to(target, false);
            self.layout_dirty = true;
            self.context_menu(w);
            return;
        }
        if let Some(field) = id
            .strip_prefix("field:")
            .and_then(|s| s.parse::<usize>().ok())
        {
            self.side.keyboard = false;
            self.side.pending_keys.clear();
            self.field = Some(field);
        } else {
            if !id.is_empty() && id != "code-gutter" {
                match id.as_str() {
                    id if id.starts_with("side:")
                        && matches!(self.side.kind, SideKind::Articles | SideKind::Files) =>
                    {
                        self.drag_origin = (x, y);
                        self.drag = Some(id.to_owned());
                        return;
                    }
                    "title" | "reveal" | "title-options"
                        if self.file.path.is_some()
                            && (e.modifiers.platform
                                || e.modifiers.control
                                || e.button == MouseButton::Right) =>
                    {
                        self.title_choices(true);
                        return;
                    }
                    "title" => {
                        if e.click_count == 2 {
                            w.zoom_window()
                        } else {
                            w.start_window_move()
                        }
                        return;
                    }
                    "divider" => {
                        if e.click_count == 2 {
                            self.side.wanted_width = 270.;
                            self.prefs.set("sideWidth", 270);
                            self.apply_prefs(w, cx);
                            cx.notify();
                            return;
                        }
                        self.drag = Some(id);
                        return;
                    }
                    _ if id.starts_with("table-row:") || id.starts_with("table-col:") => {
                        self.drag = Some(id);
                        return;
                    }
                    _ if id.starts_with("play-seek:") => {
                        self.drag = Some(id.clone());
                    }
                    "vscroll" => {
                        self.drag = Some(id);
                        self.scroll_drag = y;
                        return;
                    }
                    "noop" => return,
                    _ => (),
                }
                self.command(&id, w, cx);
                return;
            }
            if self.overlay.dialog.is_some()
                || self.overlay.quick
                || self.settings
                || !self.view.contains(x, y)
            {
                return;
            }
            self.field = None;
            self.side.pending_keys.clear();
            self.side.keyboard = false;
        }
        if self.field.is_none()
            && !self.modes.source
            && !self.doc.readonly
            && !e.modifiers.shift
            && let Some((p, col)) = self.page.missing_hit(
                x - self.view.x + self.scroll_x,
                y - self.view.y + self.scroll,
            )
        {
            self.doc.to(p, false);
            self.doc.missing_cell = Some(col);
            self.changed(false, w, cx);
            if e.button == MouseButton::Right || e.modifiers.control {
                self.context_menu(w)
            }
            return;
        }
        let (p, upstream) = self.mouse_position(x, y);
        if e.button == MouseButton::Right || e.modifiers.control {
            if !self.active().sel.range().contains(&p) {
                self.active_mut().to(p, false);
                self.layout_dirty = true
            }
            self.context_menu(w);
            return;
        }
        if self.field.is_none()
            && (e.modifiers.platform || !self.prefs.on("ctrlLink"))
            && let Some(link) = self.local_link(p)
        {
            self.open_link(&link, w, cx);
            return;
        }
        self.drag_origin = (x, y);
        if e.click_count == 1
            && id != "code-gutter"
            && !e.modifiers.shift
            && self.field.is_none()
            && !self.doc.readonly
            && self.doc.sel.range().contains(&p)
        {
            self.drag_selection = self.doc.sel;
            self.drag = Some("hold-text".into());
            return;
        }
        let d = self.active_mut();
        if e.click_count >= 3 || id == "code-gutter" {
            let range = d.line_bounds(d.line(p));
            if id == "code-gutter" && e.modifiers.shift {
                d.to(
                    if p < d.sel.anchor {
                        range.start
                    } else {
                        range.end
                    },
                    true,
                );
            } else {
                d.select(range);
            }
            self.drag_selection = d.sel;
            self.drag = Some("select-line".into())
        } else if e.click_count == 2 {
            d.select(d.word(p));
            self.drag_selection = d.sel;
            self.drag = Some("select-word".into())
        } else {
            d.to(p, e.modifiers.shift);
            d.upstream = upstream;
            self.drag = Some("select".into())
        }
        self.changed(false, w, cx)
    }
    fn extend_drag(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let (x, y) = self.mouse;
        let (p, upstream) = self.mouse_position(x, y);
        let a = self.drag_selection.range();
        let mode = self.drag.as_deref();
        if mode == Some("drag-text") {
            cx.notify();
            return;
        }
        if matches!(mode, Some("select-word" | "select-line")) {
            let d = self.active();
            let hit = if mode == Some("select-word") {
                d.word(p)
            } else {
                d.line_bounds(d.line(p))
            };
            self.active_mut().select(if hit.start < a.start {
                Selection {
                    anchor: a.end,
                    head: hit.start,
                }
            } else {
                Selection {
                    anchor: a.start,
                    head: hit.end,
                }
            })
        } else {
            self.active_mut().to(p, true);
            self.active_mut().upstream = upstream;
        }
        self.changed(false, w, cx);
        self.need_caret = false;
    }
    pub(super) fn drag_scroll(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.field.is_some()
            || !matches!(
                self.drag.as_deref(),
                Some("select" | "select-word" | "select-line" | "drag-text" | "plain-select")
            )
        {
            return;
        }
        let limit =
            |x: f32, min: f32, max: f32| (x - x.clamp(min, max.max(min))).clamp(-100., 100.) * 0.46;
        let vertical = |y, area: Rect| limit(y, area.y + 12., area.bottom() - 12.);
        if self.drag.as_deref() == Some("plain-select") {
            // The window still tracks the pointer outside the editor's hitbox.
            if self.overlay.dialog.is_none()
                && let Some(view) = self.plain_compare.as_mut()
                && view.scroll_selection(w.mouse_position(), vertical)
            {
                cx.notify();
            }
            return;
        }
        let (x, y) = self.mouse;
        let last = (self.scroll, self.scroll_x);
        self.scroll += vertical(y, self.view);
        self.scroll_x += limit(x, self.view.x + 8., self.view.right() - 8.);
        self.clamp_scroll();
        if last != (self.scroll, self.scroll_x) {
            self.last_scroll = Some(Instant::now());
            self.extend_drag(w, cx);
        }
    }
    pub(super) fn mouse_move(
        &mut self,
        e: &MouseMoveEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (x, y) = (f32::from(e.position.x), f32::from(e.position.y));
        if self.overlay.dialog.is_none()
            && let Some(view) = self.plain_compare.as_mut()
        {
            self.mouse = (x, y);
            if self.drag.as_deref() == Some("plain-select") && view.select_source(x, y, true)
                || view.hover(Some((x, y)))
            {
                cx.notify();
            }
            return;
        }
        let top = self.mouse.1 < 41.;
        let crossing = self.side.open
            && (0.0..self.side.width).contains(&self.mouse.0)
                != (0.0..self.side.width).contains(&x);
        self.mouse = (x, y);
        self.mouse_at = Instant::now();
        self.tip_pending = true;
        if self.tooltip.take().is_some() {
            cx.notify()
        }
        match self.drag.as_deref() {
            Some("hold-text") => {
                if (x - self.drag_origin.0).hypot(y - self.drag_origin.1) >= 4. {
                    self.drag = Some("drag-text".into());
                    cx.notify()
                }
                return;
            }
            Some("select" | "select-word" | "select-line" | "drag-text") => {
                self.extend_drag(w, cx);
                return;
            }
            Some(id) if id.starts_with("play-seek:") => {
                let id = id.to_owned();
                self.command(&id, w, cx);
                return;
            }
            Some(id) if id.starts_with("table-") => {
                cx.notify();
                return;
            }
            Some("divider") => {
                self.side.wanted_width = x.clamp(146., (self.screen.w * 0.64).max(146.));
                cx.notify();
                return;
            }
            Some("vscroll") => {
                self.scroll += (y - self.scroll_drag) * self.page.height / self.view.h.max(1.);
                self.scroll_drag = y;
                self.clamp_scroll();
                cx.notify();
                return;
            }
            _ => (),
        }
        let mut id = self.hit_id(x, y);
        if id.is_empty()
            && self.view.contains(x, y)
            && (e.modifiers.platform || !self.prefs.on("ctrlLink"))
            && self.field.is_none()
            && self.local_link(self.mouse_offset(x, y)).is_some()
        {
            id = "hoverlink".into()
        }
        if self.overlay.popup.is_some() {
            self.popup_target(x, y, &id, false);
        }
        if id != self.hover || top != (y < 41.) || crossing {
            self.hover = id;
            cx.notify()
        }
    }
    pub(super) fn mouse_up(&mut self, e: &MouseUpEvent, w: &mut Window, cx: &mut Context<Self>) {
        let drag = self.drag.take();
        // GPUI still delivers the release when the last move missed the window.
        if drag.as_deref() == Some("plain-select")
            && self.overlay.dialog.is_none()
            && let Some(view) = self.plain_compare.as_mut()
        {
            let (x, y) = (e.position.x.into(), e.position.y.into());
            view.select_source(x, y, true);
            view.hover(Some((x, y)));
            cx.notify();
            return;
        }
        if let Some(id) = drag.as_deref().filter(|id| id.starts_with("side:")) {
            let (x, y) = (f32::from(e.position.x), f32::from(e.position.y));
            if !cx.has_active_drag()
                && self.hit_id(x, y) == id
                && (x - self.drag_origin.0).hypot(y - self.drag_origin.1) < 4.
            {
                self.command(id, w, cx)
            }
            return;
        }
        if drag.as_deref() == Some("divider") {
            self.prefs
                .set("sideWidth", self.side.wanted_width.round() as usize);
            self.apply_prefs(w, cx);
        }
        if matches!(drag.as_deref(), Some("hold-text" | "drag-text"))
            && self.field.is_none()
            && self.doc.sel == self.drag_selection
        {
            let (x, y) = (f32::from(e.position.x), f32::from(e.position.y));
            if drag.as_deref() == Some("hold-text") {
                let (pos, upstream) = self.mouse_position(self.drag_origin.0, self.drag_origin.1);
                self.doc.to(pos, false);
                self.doc.upstream = upstream;
                self.changed(false, w, cx)
            } else if self.view.contains(x, y)
                && self
                    .doc
                    .drop_selection(self.mouse_offset(x, y), e.modifiers.alt)
            {
                self.changed(true, w, cx)
            }
        }
        if let Some(drag) = drag
            && let Some((kind, i)) = drag.split_once(':')
            && matches!(kind, "table-row" | "table-col")
            && let Ok(from) = i.parse::<usize>()
        {
            let column = kind == "table-col";
            if let Some(to) = self.table_target(column, e.position.x.into(), e.position.y.into())
                && Table::reorder(&mut self.doc, column, from, to)
            {
                self.changed(true, w, cx)
            }
        }
        cx.notify()
    }
    pub(super) fn wheel(&mut self, e: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.tip_pending = false;
        self.tooltip = None;
        let delta = e.delta.pixel_delta(px(26.));
        let dy = f32::from(delta.y);
        let (x, y) = (f32::from(e.position.x), f32::from(e.position.y));
        if self.overlay.dialog.is_none()
            && let Some(compare) = self.plain_compare.as_mut()
        {
            compare.wheel(x, y, f32::from(delta.x), dy);
        } else if self.overlay.popup.is_some() {
            self.popup_target(x, y, "", true);
            let pop = self.overlay.popup.as_mut().unwrap();
            pop.open_after = None;
            pop.scroll = (pop.scroll - dy).clamp(0., (pop.height() - pop.rect.h).max(0.));
        } else if let Some(history) = self
            .overlay
            .dialog
            .as_mut()
            .and_then(|d| d.history.as_mut())
        {
            history.wheel(x, y, dy);
        } else if self.overlay.quick {
            self.overlay.quick_highlight = true;
            self.overlay.quick_index = self
                .overlay
                .quick_index
                .saturating_add_signed(if dy > 0. { -1 } else { 1 })
                .min(self.overlay.candidates.len().saturating_sub(1));
        } else if self.settings {
            self.last_scroll = Some(Instant::now());
            if self.overlay.dialog.is_none() {
                if self.category == 4
                    && self.fields[FILTER].value().is_empty()
                    && self.export_pane.list.contains(x, y)
                {
                    self.export_pane.scroll =
                        (self.export_pane.scroll - dy).clamp(0., self.export_pane.max);
                } else {
                    self.settings_scroll = (self.settings_scroll - dy).clamp(0., self.settings_max)
                }
            }
        } else if self.side.open && self.side.area.contains(x, y) {
            self.side.scroll = (self.side.scroll - dy).clamp(0., self.side.max_scroll)
        } else if e.modifiers.platform && self.prefs.on("magnify") && self.overlay.dialog.is_none()
        {
            self.zoom(self.modes.zoom + dy * 0.001)
        } else if self.overlay.dialog.is_none() {
            self.last_scroll = Some(Instant::now());
            self.scroll -= dy;
            self.scroll_x -= f32::from(delta.x);
            self.clamp_scroll();
            self.need_caret = false;
        }
        cx.notify()
    }
    pub(super) fn drop_files(
        &mut self,
        paths: &ExternalPaths,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.settings
            || self.overlay.dialog.is_some()
            || self.plain_compare.is_some()
            || self.drop_external_in_tree(paths, w, cx)
        {
            return;
        }
        self.mouse = (w.mouse_position().x.into(), w.mouse_position().y.into());
        self.field = None;
        if self.view.contains(self.mouse.0, self.mouse.1) {
            let p = self.mouse_offset(self.mouse.0, self.mouse.1);
            self.doc.to(p, false)
        }
        if paths.0.len() > 1 && paths.0.iter().all(|path| Self::image_file(path)) {
            self.insert_images(&paths.0, w, cx);
            return;
        }
        for path in &paths.0 {
            let key = if path.is_dir() {
                "dropFolder"
            } else if storage::markdown(path) {
                "dropFile"
            } else if matches!(
                path.extension().and_then(|e| e.to_str()),
                Some(
                    "html"
                        | "htm"
                        | "docx"
                        | "rtf"
                        | "odt"
                        | "tex"
                        | "rst"
                        | "epub"
                        | "org"
                        | "textile"
                )
            ) {
                "dropImport"
            } else {
                ""
            };
            match self.prefs.get(key) {
                "Open" => self.open_path(path.clone(), w, cx),
                "Import" => self.import_file(path.clone(), w, cx),
                _ => self.insert_file(path, w, cx),
            }
        }
        self.changed(true, w, cx)
    }
}
