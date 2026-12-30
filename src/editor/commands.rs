use super::*;
use crate::{
    markdown::{BOLD, INLINE_CODE, ITALIC, MARK, MATH, STRIKE, SUB, SUP, UNDER},
    media::hash,
};
impl Editor {
    /// Whether this window displays a checkmark for the menu command.
    pub fn is_checked(&self, id: &str) -> bool {
        let d = &self.doc;
        let l = &d.index.lines[d.line(d.cursor())];
        match id {
            _ if id.starts_with("encoding:") => id[9..] == self.file.encoding,
            _ if id.starts_with("set:") => id[4..]
                .split_once(':')
                .is_some_and(|(key, value)| self.prefs.get(key) == value),
            "relaxed" => !self.prefs.on("strict"),
            "preserve" | "showBr" => self.prefs.on(id),
            "focus" => self.modes.focus,
            "writer" => self.modes.writer,
            // Version previews have their own source toggle. The underlying
            // document resumes its editing mode when the browser closes.
            "source" => {
                self.modes.source
                    && self
                        .overlay
                        .dialog
                        .as_ref()
                        .is_none_or(|d| d.history.is_none())
            }
            "plain-compare" => self.plain_compare.is_some(),
            "readonly" => d.readonly,
            "sidebar" => self.side.open,
            "devtools" => self.inspector.visible,
            "outline" => self.side.open && self.side.kind == SideKind::Outline,
            "files" => self.side.open && self.side.kind == SideKind::Files,
            "image-copy-folder" => self
                .copy_rule()
                .is_some_and(|v| !matches!(v.as_str(), "ipic" | "upload")),
            "image-document-upload" => self
                .copy_rule()
                .is_some_and(|v| matches!(v.as_str(), "upload" | "ipic")),
            "image-global" => self.copy_rule().is_none(),
            "image-markdown" | "image-html" => self.image_html_mode() == Some(id == "image-html"),
            "articles" => self.side.open && self.side.kind == SideKind::Articles,
            "search" => self.side.open && self.side.kind == SideKind::Search,
            "toolbar" | "top" | "spell" | "smartDash" | "smartQuotes" | "grammar"
            | "autocorrect" | "textReplacement" | "statusbar" | "firstIndent" | "magnify" => {
                self.prefs.on(id)
            }
            "number-code" => self.prefs.on("codeNumbers"),
            "wrap-code" => self.prefs.on("codeWrap"),
            "crlf" => d.eol == "\r\n",
            "lf" => d.eol == "\n",
            "last-line" => self.prefs.on("finalNewline"),
            "code-block" => l.kind.code(),
            "quote" => ListStyle::Quote.matches(l),
            "paragraph" => matches!(l.kind, Kind::Plain | Kind::Empty),
            "math-block" => matches!(
                l.kind,
                Kind::MathStart | Kind::MathEnd | Kind::MathSingle | Kind::Math
            ),
            "ordered" => ListStyle::Ordered.matches(l),
            "task" => ListStyle::Task.matches(l),
            "bullet" => ListStyle::Bullet.matches(l),
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                l.kind == Kind::Heading(id.as_bytes()[1] - b'0')
            }
            "bold" | "italic" | "code" | "underline" | "strike" | "sup" | "sub" | "highlight"
            | "math" => {
                let flag = match id {
                    "bold" => BOLD,
                    "italic" => ITALIC,
                    "code" => INLINE_CODE,
                    "underline" => UNDER,
                    "strike" => STRIKE,
                    "sup" => SUP,
                    "sub" => SUB,
                    "math" => MATH,
                    _ => MARK,
                };
                l.marks.iter().any(|m| {
                    m.flags & flag != 0 && m.outer.contains(&d.cursor().saturating_sub(l.start))
                })
            }
            _ => false,
        }
    }
    /// Whether this editor disables a command in the current input context.
    pub fn disabled(&self, id: &str) -> bool {
        if self.comparing() {
            return !self.plain_command_enabled(id);
        }
        if self.settings
            && !(menus::APP
                .iter()
                .chain(menus::EDIT)
                .chain(menus::SELECTION)
                .chain(menus::DELETE_RANGE)
                .chain(menus::WINDOW)
                .any(|m| m.id == id)
                || matches!(id, "new" | "open" | "new-window" | "close" | "folder"))
        {
            return true;
        }
        let d = self.active();
        let readonly = self.input_blocked();
        match id {
            "plain-compare" => self.overlay.dialog.is_some(),
            "history-delete" => {
                self.doc.readonly
                    || self
                        .overlay
                        .dialog
                        .as_ref()
                        .is_none_or(|d| d.history.is_none())
            }
            "undo" | "redo" => readonly || !d.can_undo(id == "redo"),
            "copy" | "duplicate" | "rename" | "copy-path" | "reveal"
                if self.file_list_focused() =>
            {
                self.side
                    .index
                    .and_then(|i| self.side.items.get(i))
                    .is_none_or(|item| item.path.is_none())
            }
            "paste" if self.file_list_focused() => self.file.folder.is_none(),
            "copy" | "cut" => {
                (id == "cut" && readonly)
                    || (d.sel.empty()
                        && (self.field.is_some() || !self.prefs.on("copyLine") || d.is_empty()))
            }
            "select-style" | "delete-style" => {
                d.style_range().is_none() || (id == "delete-style" && readonly)
            }
            "delete-selection" => d.sel.empty() || readonly,
            "paste" | "paste-plain" | "delete-word" | "delete-block" | "delete-line"
            | "replace-one" | "replace-all" => readonly,
            _ if id.starts_with("encoding:") => self.file.path.is_none(),
            "rename" | "move" | "revert" | "reveal" | "copy-path" | "history" | "reload"
            | "reveal-tree" | "reveal-articles" | "reveal-sidebar" => self.file.path.is_none(),
            "code-menu" | "code-copy" => !self.doc.index.lines[self.doc.line(self.doc.cursor())]
                .kind
                .code(),
            "indent-code" | "indent-selection" | "delete-code" | "language" => {
                readonly
                    || !self.doc.index.lines[self.doc.line(self.doc.cursor())]
                        .kind
                        .code()
            }
            "math-copy" | "math-image" | "copy-tex" | "copy-mathml" | "delete-math" => {
                self.formula().is_none() || (id == "delete-math" && readonly)
            }
            "figure-png" | "figure-jpg" | "figure-svg" => self.current_figure().is_none(),
            "look-up" => self.field.is_some() || d.is_empty(),
            "web-search" => d.sel.empty(),
            "open-link" | "copy-link" => {
                self.field.is_some() || self.local_link(self.doc.cursor()).is_none()
            }
            "edit-link" | "unlink" => readonly || self.editable_link().is_none(),
            "export-again" | "export-previous" => self.last_export.is_none(),
            "save" => self.doc.readonly,
            "copy-table" => !self.doc.index.lines[self.doc.line(self.doc.cursor())]
                .kind
                .table(),
            "table" | "image-copy-folder" | "image-document-upload" => readonly,
            "image-global" => readonly || self.copy_rule().is_none(),
            "insert-menu" | "remove-block" => readonly,
            "image-markdown" | "image-html" | "syntax-menu" => {
                readonly || self.image_html_mode().is_none()
            }
            _ if menus::IMAGE.iter().any(|e| e.id == id)
                || menus::IMAGE_SCALE.iter().any(|e| e.id == id) =>
            {
                readonly
                    && !matches!(
                        id,
                        "image-open"
                            | "image-open-file"
                            | "copy-file-image"
                            | "image-reload"
                            | "settings-images"
                    )
            }
            _ if menus::TABLE.iter().any(|e| e.id == id) => {
                readonly
                    || !self.doc.index.lines[self.doc.line(self.doc.cursor())]
                        .kind
                        .table()
            }
            _ => {
                readonly
                    && menus::PARAGRAPH
                        .iter()
                        .chain(menus::FORMAT)
                        .chain(menus::ALERT)
                        .chain(menus::LIST_INDENT)
                        .chain(menus::TASK_STATUS)
                        .any(|item| item.id == id)
            }
        }
    }
    pub(super) fn update_menus(&mut self, cx: &mut Context<Self>) {
        let mut checked = vec![self.theme.name.as_str()];
        let mut disabled = Vec::new();
        for item in menus::all() {
            if item.id == "-" {
                continue;
            }
            if self.is_checked(item.id) {
                checked.push(item.id)
            }
            let blocked = if item.id == "undo" && self.file_list_focused() {
                cx.global::<Runtime>().last_file_change.is_none()
            } else {
                self.disabled(item.id)
            };
            if blocked {
                disabled.push(item.id)
            }
        }
        let key = hash((&checked, &disabled, self.prefs.zh()));
        if self.menu_state != key {
            if self.menu_state == 0 {
                menus::install(cx, &self.prefs, &checked, &disabled)
            } else {
                menus::update(cx, &self.prefs, &checked, &disabled)
            }
            self.menu_state = key;
        }
    }
    pub(super) fn option(&self, id: &str) -> Choice {
        if id == "-" {
            return Choice::separator();
        }
        if let Some(entry) = menus::lookup(id) {
            let mut item = Choice::new(id, entry.title(&self.prefs), entry.icon);
            item.checked = self.is_checked(id);
            item.enabled = !self.disabled(id);
            item.key = if Self::has_submenu(id) {
                "›".to_string()
            } else {
                menus::shortcut_label(entry)
            };
            item
        } else {
            debug_assert!(false, "Unregistered popup command: {id}");
            let mut choice = Choice::new("noop", self.tr("Unavailable", "不可用"), "");
            choice.enabled = false;
            choice
        }
    }
    pub(super) fn has_submenu(id: &str) -> bool {
        matches!(
            id,
            "insert-menu" | "side-copy-menu" | "side-move-menu" | "context-services" | "autofill"
        ) || menus::submenu(id).is_some()
    }
    fn subitems(&mut self, id: &str, w: &Window) -> Option<Vec<Choice>> {
        if id == "paragraph-menu" && self.overlay.popup.as_ref().is_some_and(|p| p.context) {
            return Some(
                [
                    "h1",
                    "h2",
                    "h3",
                    "h4",
                    "h5",
                    "h6",
                    "-",
                    "quote",
                    "ordered",
                    "bullet",
                    "task",
                    "-",
                    "paragraph",
                ]
                .iter()
                .map(|id| {
                    let mut choice = self.option(id);
                    choice.icon.clear();
                    choice
                })
                .collect(),
            );
        }
        if id == "autofill" {
            return Some(self.contact_choices());
        }
        if id == "context-services" {
            return Some(self.service_choices(w));
        }
        if matches!(id, "side-copy-menu" | "side-move-menu") {
            return Some(self.tree_destinations(id == "side-copy-menu"));
        }
        if id == "export" {
            let mut entries = crate::export::profiles::list(&self.prefs)
                .into_iter()
                .map(|e| {
                    let id = format!("export-{}", e.id);
                    let mut choice = Choice::new(&id, e.title(&self.prefs), "");
                    choice.enabled = !self.disabled(&id);
                    choice
                })
                .collect::<Vec<_>>();
            entries.extend(
                menus::EXPORT
                    .iter()
                    .skip_while(|e| e.id != "-")
                    .map(|e| self.option(e.id)),
            );
            return Some(entries);
        }
        if id == "insert-menu" {
            let links = &["link", "image"][..];
            let context = self.overlay.popup.as_ref().is_some_and(|p| p.context);
            return Some(
                [
                    "table",
                    "code-block",
                    "math-block",
                    "html-block",
                    "image-local",
                    "rule",
                    "toc",
                    "link-ref",
                    "footnote",
                    "yaml",
                ]
                .iter()
                .chain(if context { links } else { &[] })
                .map(|id| self.option(id))
                .collect(),
            );
        }
        Some(
            menus::submenu(id)?
                .iter()
                .map(|item| self.option(item.id))
                .collect(),
        )
    }
    pub(super) fn open_submenu(&mut self, keyboard: bool, w: &Window) -> bool {
        let Some(parent) = self.overlay.popup.as_mut() else {
            return false;
        };
        parent.open_after = None;
        let current = &parent.items[parent.hot];
        if !current.enabled {
            return false;
        }
        let id = current.id.clone();
        let Some(entries) = self.subitems(&id, w) else {
            return false;
        };
        let parent = self.overlay.popup.take().unwrap();
        let at = (
            parent.rect.right(),
            parent.rect.y + parent.item_offset(parent.hot) - parent.scroll,
        );
        self.popup(entries, at);
        if let Some(pop) = &mut self.overlay.popup {
            pop.keyboard = keyboard;
            pop.context = parent.context;
            pop.parent = Some(Box::new(parent));
            if keyboard {
                pop.scroll = (pop.item_offset(pop.hot) + 38. - self.screen.h.min(505.)).max(0.)
            }
        }
        true
    }
    pub(super) fn popup_back(&mut self) {
        if let Some(mut parent) = self
            .overlay
            .popup
            .as_mut()
            .and_then(|pop| pop.parent.take())
        {
            parent.keyboard = true;
            self.overlay.popup = Some(*parent);
        }
    }
    fn popup_menu(&mut self, ids: &[&str]) {
        let items = ids.iter().map(|id| self.option(id)).collect();
        self.popup(items, self.mouse)
    }
    pub(super) fn context_menu(&mut self, w: &Window) {
        let mut items = Vec::new();
        if self.field.is_none() {
            if self.prefs.on("spell") && !self.literal_context() {
                let word = self.doc.slice(self.spelling.word(&self.doc));
                if !word.is_empty()
                    && let Some(list) =
                        mac::call("suggest", json!({"word":word,"tag":self.spelling.tag()}))
                            .as_array()
                {
                    for item in list.iter().take(5).filter_map(Value::as_str) {
                        items.push(Choice::new(&format!("correct:{item}"), item, ""))
                    }
                    items.push(self.option("learn"));
                    items.push(self.option("ignore-word"));
                    items.push(self.option("unlearn"));
                    items.push(Choice::separator())
                }
            }
            if self.local_link(self.doc.cursor()).is_some() {
                items.extend(
                    ["open-link", "copy-link", "edit-link", "unlink"].map(|id| self.option(id)),
                );
                items.push(Choice::separator())
            }
            let l = &self.doc.index.lines[self.doc.line(self.doc.cursor())];
            if l.kind.code() {
                items.extend(
                    [
                        "language",
                        "code-copy",
                        "indent-code",
                        "indent-selection",
                        "delete-code",
                        "-",
                    ]
                    .map(|id| self.option(id)),
                )
            }
            if self.formula().is_some() {
                items.extend(
                    [
                        "math-copy",
                        "copy-tex",
                        "copy-mathml",
                        "math-image",
                        "delete-math",
                        "-",
                    ]
                    .map(|id| self.option(id)),
                )
            }
            if self.current_figure().is_some() {
                items.extend(
                    ["figure-png", "figure-jpg", "figure-svg", "-"].map(|id| self.option(id)),
                )
            }
            if matches!(l.kind, Kind::Image(_))
                || l.marks.iter().any(|m| {
                    m.flags & markdown::IMAGE != 0
                        && m.outer.contains(&(self.doc.cursor() - l.start))
                })
            {
                items.extend(
                    [
                        "image-open-file",
                        "image-open",
                        "image-copy",
                        "upload-one",
                        "image-zoom",
                        "image-menu",
                        "-",
                    ]
                    .map(|id| self.option(id)),
                )
            }
            if l.kind.table() {
                items.extend(
                    [
                        "row-after",
                        "col-after",
                        "row-delete",
                        "col-delete",
                        "table-menu",
                        "-",
                    ]
                    .map(|id| self.option(id)),
                )
            }
        }
        let selected = !self.active().sel.empty();
        if self.field.is_none() && !self.doc.is_empty() {
            let mut lookup = self.option("look-up");
            if selected {
                let mut preview = self
                    .doc
                    .selected()
                    .chars()
                    .take(23)
                    .map(|c| if c.is_control() { ' ' } else { c })
                    .collect::<String>();
                if preview.chars().count() == 23 {
                    preview.pop();
                    preview.push('…')
                }
                lookup.label = format!("{} “{}”", lookup.label, preview.trim());
            }
            items.push(lookup);
        }
        if selected {
            items.push(self.option("web-search"));
        }
        if items.last().is_some_and(|i| i.id != "-") {
            items.push(Choice::separator());
        }
        for id in ["cut", "copy", "paste"] {
            let mut item = self.option(id);
            item.key.clear();
            items.push(item)
        }
        if self.field.is_some() {
            items.push(self.option("paste-plain"));
            items.push(self.option("select-all"));
        } else {
            let mut clipboard = self.option("clipboard");
            clipboard.label.push('…');
            clipboard.icon = "doc.on.clipboard.fill".into();
            items.push(clipboard);
        }
        if selected {
            let mut delete = self.option("delete-selection");
            delete.label = self.tr("Delete", "删除").to_owned();
            items.push(delete);
        }
        if self.field.is_none() {
            items.push(Choice::separator());
            if !self.modes.source {
                items.extend(
                    ["paragraph-menu", "format-menu", "insert-menu"].map(|id| self.option(id)),
                );
                items.push(Choice::separator());
            }
            if selected {
                items.push(self.option("speech"));
                items.push(self.option("share-selection"));
                items.push(Choice::separator());
            }
            if !self.doc.readonly {
                let mut fill = Choice::new(
                    "autofill",
                    self.tr("AutoFill", "自动填充"),
                    "rectangle.and.pencil.and.ellipsis",
                );
                fill.key = "›".into();
                fill.enabled = self.doc.marked.is_none();
                items.push(fill);
                items.push(Choice::separator());
                items.extend(self.camera_choices(w));
            }
            let mut services = self.option("services");
            services.id = "context-services".into();
            services.icon = "gearshape.2".to_owned();
            services.key = "›".into();
            items.push(services);
        }
        if self.field.is_none() && self.prefs.on("inspectMenu") {
            items.push(Choice::separator());
            items.push(self.option("inspect-element"));
        }
        self.popup(items, self.mouse);
        if let Some(p) = &mut self.overlay.popup {
            p.context = true
        }
    }
    fn escape(&mut self, manual: bool, w: &mut Window, cx: &mut Context<Self>) {
        if self.drag.take().is_some() {
            cx.notify();
            return;
        }
        if self.overlay.popup.take().is_some() {
            return;
        }
        if self.field == Some(LANGUAGE) {
            self.field = None;
            self.language_suggestions.clear();
            self.language_index = None;
            return;
        }
        if let Some(history) = self
            .overlay
            .dialog
            .as_mut()
            .and_then(|d| d.history.as_mut())
            && history.confirming
        {
            history.confirming = false;
            cx.notify();
            return;
        }
        if let Some(dialog) = self.overlay.dialog.take() {
            if let Some(mut history) = dialog.history {
                history.clear(w);
            }
            self.overlay.relocation = None;
            self.overlay.link_target = None;
            self.overlay.image_request = None;
            self.cancel_pending(cx);
            self.field = None;
            return;
        }
        if self.overlay.quick {
            self.stop_quick();
            return;
        }
        if self.overlay.stats {
            self.overlay.stats = false;
            return;
        }
        if self.field == Some(FILTER) && !self.fields[FILTER].value().is_empty() {
            self.set_field(FILTER, "");
            self.settings_scroll = 0.;
            return;
        }
        if self.field == Some(SIDE)
            || self.side.keyboard
            || (self.field.is_none()
                && self.side.open
                && self.side.kind == SideKind::Search
                && !self.search.visible)
        {
            self.side.pending_keys.clear();
            if self.side.kind == SideKind::Search {
                self.switch_side(self.side.previous_kind);
                return;
            }
            self.side.search = false;
            self.side.keyboard = false;
            self.side.refresh = true;
            self.field = None;
            return;
        }
        if self.search.visible {
            self.field = None;
            self.search.visible = false;
            self.search.matches.clear();
            return;
        }
        if self.inspector.visible {
            self.hide_inspector(w, cx);
            return;
        }
        if manual
            && !self.settings
            && !self.modes.source
            && self.field.is_none()
            && !self.input_blocked()
            && self.doc.sel.empty()
            && self.doc.marked.is_none()
        {
            if let Some((outer, _, false)) = self.formula() {
                let shown = self
                    .overlay
                    .math_override
                    .filter(|(at, _)| *at == outer.start)
                    .map_or(self.prefs.on("mathPreview"), |(_, shown)| shown);
                self.overlay.math_override = Some((outer.start, !shown));
                self.layout_dirty = true;
                return;
            }
            if self.prefs.on("emoji") && !self.literal_context() {
                self.emoji_completion(true);
                if self.overlay.popup.is_some() {
                    return;
                }
            }
        }
        if self.modes.focus {
            self.modes.focus = false;
            self.layout_dirty = true;
            return;
        }
        if !self.doc.sel.empty() {
            self.doc.to(self.doc.cursor(), false);
            self.layout_dirty = true
        }
    }
    fn choose_dialog(&mut self, secondary: bool, w: &mut Window, cx: &mut Context<Self>) {
        let Some(dialog) = self.overlay.dialog.take() else {
            return;
        };
        let s = self.fields[FIRST].value();
        let other = self.fields[SECOND].value();
        self.field = None;
        let id = dialog.id.as_str();
        let p = self.doc.revision;
        match id {
            "diagram-options" => {
                if let Some(draft) = dialog.diagram_options.as_deref() {
                    let Some(padding) = s.trim().parse::<usize>().ok().filter(|n| *n <= 1000)
                    else {
                        self.overlay.dialog = Some(dialog);
                        self.select_field(FIRST);
                        return;
                    };
                    self.save_diagram_options(draft, padding, w, cx);
                }
            }
            "update-available" | "update-ready" | "update-manual" | "update-failed" => {
                self.update_dialog_choice(id, secondary, w, cx);
            }
            "open-failed" => {
                if secondary {
                    self.panel("open", None, w);
                } else if let Some(retry) = dialog.retry {
                    self.retry_open(retry, w, cx);
                }
            }
            "command-output" => mac::clipboard(&dialog.body, None),
            key if key.starts_with("preset-") => self.preset_accept(key, &s, w, cx),
            "inspect-rule" => self.preview_rule(if secondary { "" } else { &s }, w, cx),
            "relocate-document" => {
                if let Some(action) = self.overlay.relocation.take() {
                    self.apply_doc_move(action, !secondary, w, cx)
                }
            }
            "new-link-target" => {
                if let Some(path) = self.overlay.link_target.take() {
                    self.create_link_target(path, w, cx);
                }
            }
            "share-save" => {
                self.pending = Some(Pending::Share);
                self.save_document(self.doc.readonly, w, cx);
            }
            "pending" if secondary => self.finish_pending(w, cx),
            "pending" => self.save_document(false, w, cx),
            "discard" => self.finish_pending(w, cx),
            "conflict" if secondary => {
                if let Some(dest) = self.file.path.clone() {
                    self.save_to(&dest, true, w, cx)
                }
            }
            "conflict" => self.save_document(true, w, cx),
            "table" | "resize-table" => {
                let cols = s.trim().parse::<usize>().unwrap_or(0);
                let rows = other.trim().parse::<usize>().unwrap_or(0);
                if !(1..=100).contains(&cols) || !(1..=1000).contains(&rows) {
                    self.overlay.dialog = Some(dialog);
                    self.select_field(if (1..=100).contains(&cols) {
                        SECOND
                    } else {
                        FIRST
                    });
                    self.notify(self.tr(
                        "Enter 1–100 columns and 1–1000 rows",
                        "请输入 1 至 100 列，1 至 1000 行",
                    ));
                    cx.notify();
                    return;
                }
                if id == "table" {
                    let v = crate::table::template(rows, cols, self.doc.eol);
                    self.block(&v, 2);
                } else {
                    Table::apply(&mut self.doc, TableOp::Resize(rows, cols));
                }
            }

            "line-jump" => {
                if let Ok(n) = s.parse::<usize>() {
                    self.goto(
                        self.doc
                            .line_bounds(n.saturating_sub(1).min(self.doc.lines() - 1))
                            .start,
                        w,
                        cx,
                    )
                }
            }
            "rename" | "side-rename" | "new-folder" | "new-file" => self.fs_action(id, &s, w, cx),
            "side-trash" => {
                if let Some(path) = self.context_path.take() {
                    let result = mac::call("trash", json!({"path":path}));
                    if let Some(error) = result.as_str() {
                        self.notify(error)
                    } else {
                        self.did_trash(
                            &path,
                            result["target"]
                                .as_str()
                                .filter(|s| !s.is_empty())
                                .map(Path::new),
                            w,
                            cx,
                        )
                    }
                }
            }
            "reset" => {
                self.prefs.reset();
                self.apply_prefs(w, cx)
            }
            "image-size" => self.resize_image(&s, &other),
            "image-request" => self.accept_image_request(w, cx),
            "test_uploader" => self.test_uploader(w, cx),
            "edit-link" => self.set_link(Some((&s, &other))),
            "image-trash" => self.trash_current_image(),
            "clear_recent" => {
                if let Err(error) = storage::clear_recent(secondary) {
                    self.notify(error.to_string());
                    return;
                }
                mac::call("clearRecent", json!({}));
                self.menu_state = 0
            }
            _ if id.starts_with("set:") => {
                let key = &id[4..];
                if SETTINGS
                    .iter()
                    .find(|v| v.key == key)
                    .is_some_and(|v| v.choices == "number")
                    && s.parse::<usize>().is_err()
                {
                    self.notify(self.tr("Enter a number", "请输入数字"));
                    return;
                }
                self.prefs.set(key, s);
                self.apply_prefs(w, cx)
            }
            _ => (),
        }
        if self.doc.revision != p {
            self.changed(true, w, cx)
        }
    }
    fn navigation(&mut self, id: &str, w: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.overlay.dialog.is_none()
            && let Some(view) = self.plain_compare.as_ref()
        {
            if id == "copy" {
                view.copy();
                return true;
            }
            if matches!(id, "plain-compare" | "escape") {
                if self.close_plain_compare(w) {
                    // The writing page still has its pre-comparison width.
                    self.anchor_scroll();
                }
                return true;
            }
            return self.disabled(id);
        }
        if id == "escape" || id == "cancel" {
            if self
                .overlay
                .popup
                .as_ref()
                .is_some_and(|p| p.parent.is_some())
            {
                self.popup_back();
                cx.notify();
            } else if self.settings
                && self.overlay.dialog.is_none()
                && self.overlay.popup.is_none()
                && self.fields[FILTER].value().is_empty()
            {
                w.remove_window()
            } else {
                self.escape(id == "escape", w, cx)
            }
            return true;
        }
        if let Some(pop) = self.overlay.popup.as_mut() {
            pop.open_after = None;
            match id {
                "right" => {
                    self.open_submenu(true, w);
                    return true;
                }
                "left" => {
                    self.popup_back();
                    return true;
                }
                "up" | "down" => {
                    let n = pop.items.len();
                    if !pop.keyboard
                        && !pop.items[pop.hot].checked
                        && pop.items[pop.hot].id != self.hover
                    {
                        pop.hot = if id == "up" { 0 } else { n - 1 };
                    }
                    for _ in 0..n {
                        pop.hot = (pop.hot + if id == "up" { n - 1 } else { 1 }) % n;
                        if pop.items[pop.hot].id != "-" && pop.items[pop.hot].enabled {
                            break;
                        }
                    }
                    let y = pop.item_offset(pop.hot);
                    pop.keyboard = true;
                    pop.scroll = pop.scroll.min(y).max(y + 36. - pop.rect.h).max(0.);
                    return true;
                }
                "enter" | "tab" => {
                    let item = pop.items[pop.hot].clone();
                    if self.open_submenu(true, w) {
                        return true;
                    }
                    self.overlay.popup = None;
                    if item.enabled {
                        self.command(&item.id, w, cx)
                    }
                    return true;
                }
                _ => self.overlay.popup = None,
            }
        }
        if self.field == Some(LANGUAGE) {
            match id {
                "enter" | "tab" | "accept" => {
                    let chosen = self.language_index.or_else(|| {
                        (id == "tab" && !self.language_suggestions.is_empty()).then_some(0)
                    });
                    self.finish_language(chosen, w, cx);
                    return true;
                }
                "up" | "down" => {
                    if self.language_suggestions.is_empty() {
                        self.language_matches()
                    }
                    let count = self.language_suggestions.len();
                    if count > 0 {
                        let next = if id == "down" {
                            self.language_index.map_or(0, |i| (i + 1) % count)
                        } else {
                            self.language_index
                                .map_or(count - 1, |i| (i + count - 1) % count)
                        };
                        self.language_index = Some(next);
                    }
                    return true;
                }
                "save" | "save-as" | "close" | "source" | "plain-compare" | "quit" | "readonly" => {
                    self.finish_language(None, w, cx)
                }
                _ => (),
            }
        }
        if let Some(d) = &self.overlay.dialog {
            if d.history.is_some() {
                self.version_action(id, w, cx);
                return true;
            }
            match id {
                "accept" | "enter" | "secondary" => {
                    self.choose_dialog(id == "secondary", w, cx);
                    return true;
                }
                "tab" | "backtab" => {
                    if d.labels.len() > 1 {
                        self.select_field(if self.field == Some(FIRST) {
                            SECOND
                        } else {
                            FIRST
                        })
                    }
                    return true;
                }
                "close" => {
                    self.escape(false, w, cx);
                    return true;
                }
                _ if self.field.is_none() => return true,
                _ => (),
            }
        }
        if self.overlay.quick {
            match id {
                "up" | "down" => {
                    self.overlay.quick_highlight = true;
                    let i = &mut self.overlay.quick_index;
                    *i = i
                        .saturating_add_signed(if id == "up" { -1 } else { 1 })
                        .min(self.overlay.candidates.len().saturating_sub(1));
                    return true;
                }
                "enter" => {
                    let i = self.overlay.quick_index;
                    self.command(&format!("quick:{i}"), w, cx);
                    return true;
                }
                _ => (),
            }
        }
        if matches!(self.field, Some(FIND | REPLACE)) {
            match id {
                "tab" | "backtab" => {
                    if self.search.replace {
                        self.select_field(if self.field == Some(FIND) {
                            REPLACE
                        } else {
                            FIND
                        })
                    } else {
                        self.field = None
                    }
                    return true;
                }
                "enter" | "soft" => {
                    self.find_action(if id == "soft" {
                        "prev"
                    } else if self.field == Some(REPLACE) {
                        "replace-one"
                    } else {
                        "next"
                    });
                    return true;
                }
                _ => (),
            }
        }
        if self.navigate_side(id, w, cx) {
            return true;
        }
        if self.move_cursor(id) {
            self.changed(false, w, cx);
            return true;
        }
        false
    }
    fn edit_action(&mut self, id: &str, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let blocked = self.input_blocked();
        let before = self.active().revision;
        let body = self.field.is_none();
        let block = body && !self.modes.source;
        if !blocked
            && block
            && id == "backtab"
            && self.prefs.on("codeAutoTab")
            && !self.doc.sel.empty()
            && self.doc.index.lines[self.doc.line(self.doc.cursor())]
                .kind
                .code()
        {
            self.code_action("indent-selection", w, cx);
            return true;
        }
        if !blocked
            && block
            && id == "backspace"
            && self.doc.sel.empty()
            && self.automatic_language.take()
                == Some((self.doc.index.generation, self.doc.cursor()))
        {
            self.doc.undo(false);
            self.changed(true, w, cx);
            return true;
        }
        let join = if !blocked && block && matches!(id, "delete" | "backspace") {
            self.page.join_continuation(&self.doc, id == "delete")
        } else {
            None
        };
        let d = self.active_mut();
        let kind = &d.index.lines[d.line(d.cursor())].kind;
        let table = block && kind.table();
        match id {
            "select-line" if table => {
                Table::apply(d, TableOp::SelectRow);
            }
            "select-block" if table => {
                Table::apply(d, TableOp::SelectCell);
            }
            "delete-line" if table && !blocked => {
                Table::apply(d, TableOp::DeleteRow);
            }
            "above" | "below" if table && !blocked => {
                Table::apply(
                    d,
                    if id == "above" {
                        TableOp::RowBefore
                    } else {
                        TableOp::RowAfter
                    },
                );
            }
            "select-all" if block && kind.code() => {
                let group = d.index.group(d.line(d.cursor()));
                let begin = d.line_bounds(group.start).end;
                let end =
                    group.end - usize::from(d.index.lines[group.end - 1].kind == Kind::FenceEnd);
                let inside = if end > group.start + 1 {
                    d.line_bounds(group.start + 1).start..d.line_bounds(end - 1).end
                } else {
                    begin..begin
                };
                if d.sel.range() == inside {
                    d.select(0..d.len())
                } else {
                    d.select(inside)
                }
            }
            "undo" | "redo" if !blocked => d.undo(id == "redo"),
            "select-all" => d.select(0..d.len()),
            "select-word" => d.select(d.word(d.cursor())),
            "select-line" => d.select(d.current()),
            "select-style" => {
                if let Some(r) = d.style_range() {
                    d.select(r)
                }
            }
            "select-block" if body => {
                let r = d.paragraph();
                d.select(r)
            }
            "cut" | "copy" | "copy-md" | "copy-text" | "copy-html" | "copy-plain-html"
            | "copy-word" | "copy-image" | "code-copy" | "copy-table" => self.copy(id, w),
            "paste" | "paste-plain" if !blocked => self.paste(id == "paste-plain", w, cx),
            _ if blocked => return false,
            "backspace" | "delete" | "delete-selection" | "delete-word" | "erase-start"
            | "erase-end" | "erase-word" | "erase-forward"
                if table && Table::replace_cells(d, "") => {}
            "delete-style" => {
                if let Some(r) = d.style_range() {
                    d.replace(r, "")
                }
            }
            "delete-selection" => {
                if !d.sel.empty() {
                    d.insert("")
                }
            }
            "delete-block" => {
                let r = d.paragraph();
                d.replace(r, "")
            }
            "delete-word" => {
                let d = self.active_mut();
                if d.sel.empty() {
                    let mut word = d.word(d.cursor());
                    if table && let Some(cell) = Table::cell(d, d.cursor()) {
                        word = word.start.clamp(cell.start, cell.end)
                            ..word.end.clamp(cell.start, cell.end);
                    }
                    if !word.is_empty() {
                        d.replace(word, "")
                    }
                } else {
                    d.insert("")
                }
            }
            "delete-line" => {
                let d = self.active_mut();
                let mut r = d.selected_lines();
                if r.end < d.len() {
                    r.end = d.line_bounds(d.line(r.end) + 1).start
                } else if r.start > 0 {
                    r.start = d.line_bounds(d.line(r.start) - 1).end
                }
                d.replace(r, "");
            }
            "erase-start" | "erase-end" => {
                let p = self.active().cursor();
                let visible = self
                    .active_page()
                    .0
                    .row_at(p)
                    .map(|r| r.range().start..r.offset(r.rect.right() + 1.));
                let d = self.active_mut();
                if d.sel.empty() {
                    let mut line = if table {
                        Table::cell(d, p).unwrap_or(p..p)
                    } else {
                        d.current()
                    };
                    if let Some(row) = visible.filter(|r| (r.start..=r.end).contains(&p)) {
                        line.start = line.start.max(row.start);
                        line.end = line.end.min(row.end);
                    }
                    if !(line.start..=line.end).contains(&p) || line.is_empty() {
                        return true;
                    }
                    d.replace(
                        if id == "erase-start" {
                            line.start..p
                        } else {
                            p..line.end
                        },
                        "",
                    )
                } else {
                    d.insert("")
                }
            }
            "erase-word" | "erase-forward" if table && d.sel.empty() => {
                let p = d.cursor();
                if let Some(cell) = Table::cell(d, p)
                    && (cell.start..=cell.end).contains(&p)
                {
                    let to = d
                        .step(p, id == "erase-forward", true)
                        .clamp(cell.start, cell.end);
                    if p != to {
                        d.replace(p.min(to)..p.max(to), "");
                    }
                }
            }
            "backspace" | "delete" if table && d.missing_cell.is_some() => return true,
            "backspace" | "delete"
                if table && d.sel.empty() && Table::edge(d, id == "delete").is_some() =>
            {
                return true;
            }
            "backspace" | "delete" if join.is_some() => d.replace(join.unwrap(), ""),
            "backspace" if block && d.remove_prefix() => {}
            "backspace" | "delete" | "erase-word" | "erase-forward" => {
                let empty_after_sep = block && id == "backspace" && self.doc.sel.empty() && {
                    let n = self.doc.line(self.doc.cursor());
                    let lines = &self.doc.index.lines;
                    lines[n].kind == Kind::Empty
                        && n >= 2
                        && crate::layout::is_block_separator(lines, n - 1)
                        && lines.get(n + 1).is_some_and(|l| l.kind == Kind::Empty)
                };
                if empty_after_sep {
                    let n = self.doc.line(self.doc.cursor());
                    let range =
                        self.doc.index.lines[n - 1].start..self.doc.index.lines[n + 1].start;
                    let back = self.doc.index.lines[n - 2].end();
                    self.doc.replace(range, "");
                    self.doc.to(back, false);
                } else {
                    let pair = if self.field.is_none()
                        && !self.modes.source
                        && id == "backspace"
                        && self.doc.sel.empty()
                    {
                        let end = self.doc.cursor();
                        let token = self.doc.slice(self.doc.step(end, false, false)..end);
                        self.prefs.auto_pair(&token)
                    } else {
                        false
                    };
                    self.active_mut().erase(
                        matches!(id, "delete" | "erase-forward"),
                        id.starts_with("erase-"),
                        pair,
                    );
                    if block && id == "backspace" && self.doc.sel.empty() {
                        let n = self.doc.line(self.doc.cursor());
                        if crate::layout::is_block_separator(&self.doc.index.lines, n) {
                            self.doc.to(self.doc.index.lines[n - 1].end(), false);
                        }
                    }
                }
            }
            "enter" | "soft" => {
                if self.field.is_some() {
                    return true;
                }
                if !self.modes.source
                    && self.doc.index.lines[self.doc.line(self.doc.cursor())]
                        .kind
                        .table()
                {
                    if id == "soft" {
                        self.doc.insert("<br>")
                    } else {
                        Table::apply(&mut self.doc, TableOp::RowAfter);
                    }
                } else if id == "soft"
                    || self.modes.source
                    || (!self.fence_return(w, cx)
                        && !self.code_return()
                        && !Table::complete_header(&mut self.doc))
                {
                    self.doc.enter_indented(
                        id == "soft",
                        self.modes.source,
                        self.prefs.on("autoIndent"),
                        self.prefs.get("orderedStyle") == "One",
                        (!self.prefs.on("prettyIndent") && !self.prefs.on("strict"))
                            .then(|| self.prefs.indent_size(false)),
                    )
                }
            }
            "tab" | "backtab" => {
                if self.field.is_some() {
                    return true;
                }
                if !self.modes.source
                    && Table::apply(
                        &mut self.doc,
                        if id == "tab" {
                            TableOp::Next
                        } else {
                            TableOp::Previous
                        },
                    )
                {
                } else {
                    let l = &self.doc.index.lines[self.doc.line(self.doc.cursor())];
                    let count = self.prefs.indent_size(l.kind.code());
                    if id == "backtab" || !self.doc.sel.empty() || l.kind == Kind::Item {
                        self.doc.indent(id == "backtab", count)
                    } else if count == 0 {
                        self.doc.insert("\t")
                    } else {
                        self.doc.insert(&" ".repeat(count))
                    }
                }
            }
            _ => return false,
        }
        self.changed(before != self.active().revision, w, cx);
        true
    }

    pub fn command(&mut self, id: &str, w: &mut Window, cx: &mut Context<Self>) {
        cx.notify();
        if let Some((cols, rows)) = id
            .strip_prefix("cell-grid:")
            .and_then(|s| s.split_once(','))
            && self
                .overlay
                .dialog
                .as_ref()
                .is_some_and(|d| matches!(d.id.as_str(), "table" | "resize-table"))
        {
            self.set_field(FIRST, cols);
            self.set_field(SECOND, rows);
            self.choose_dialog(false, w, cx);
            return;
        }
        if self.settings
            && let Some(key) = id.strip_prefix("diagram:")
        {
            self.diagram_command(key);
            return;
        }
        if self.settings && id == "edit-code-language" && self.overlay.dialog.is_none() {
            let value = self.prefs.get("codeLang").to_owned();
            self.prompt(
                "set:codeLang",
                self.tr("Default Code Language", "默认代码语言"),
                self.tr(
                    "Use a language name such as rust or python. Leave empty for no default.",
                    "填写语言名，例如 rust 或 python。留空则不指定默认语言。",
                ),
                &[("", &value)],
                self.tr("OK", "好"),
                "",
            );
            return;
        }
        if self.settings
            && id.starts_with("preset:")
            && self
                .overlay
                .dialog
                .as_ref()
                .is_none_or(|d| d.id == "preset-template" && id.starts_with("preset:template"))
        {
            self.preset_action(&id[7..], w, cx);
            return;
        }
        if self.navigation(id, w, cx) || self.edit_action(id, w, cx) {
            return;
        }
        if self.overlay.dialog.is_some() {
            return;
        }
        if !self.settings && (id == "devtools" || id.starts_with("inspect-")) {
            self.inspect_command(id, w, cx);
            return;
        }
        if let Some(entries) = self.subitems(id, w) {
            self.popup(entries, self.mouse);
            return;
        }
        if let Some((prefix, v)) = id.split_once(':') {
            match prefix {
                "pick-contact" => self.pick_contact(w, v),
                "run-service" => {
                    self.run_service(w, v);
                    return;
                }
                "side-copy-to" | "side-move-to" => {
                    if let Some(path) = self.context_path.clone() {
                        self.transfer_entry(&path, Path::new(v), prefix == "side-copy-to", w, cx);
                    }
                    return;
                }
                "ancestor" => {
                    if let Some(p) = self
                        .file
                        .path
                        .as_deref()
                        .and_then(|file| file.ancestors().nth(v.parse().ok()?))
                    {
                        if v == "0" {
                            mac::call("reveal", json!({"path":p}));
                        } else {
                            mac::open(p);
                        }
                    }
                    return;
                }
                "column-left" | "column-center" | "column-right"
                    if self.field.is_none() && !self.modes.source =>
                {
                    let alignment = match prefix {
                        "column-center" => Align::Center,
                        "column-right" => Align::Right,
                        _ => Align::Left,
                    };
                    if let Ok(column) = v.parse()
                        && Table::align_column(&mut self.doc, column, alignment)
                    {
                        self.changed(true, w, cx);
                    }
                }
                _ if prefix.starts_with("play-") => {
                    if let Ok(n) = v.parse::<usize>() {
                        self.playback(prefix, n, w, cx)
                    }
                }
                "image-zoom" if !self.doc.readonly => {
                    if let Ok(percent) = v.parse::<usize>() {
                        self.scale_image(percent);
                        self.changed(true, w, cx)
                    }
                }
                "encoding" if self.file.path.is_some() => {
                    self.pending = Some(Pending::Encoding(v.to_owned()));
                    self.approve_transition(w, cx)
                }
                "syntax" if self.field == Some(LANGUAGE) => {
                    self.finish_language(v.parse().ok(), w, cx)
                }
                "match-fold" | "match-more" => {
                    if let Ok(index) = v.parse() {
                        self.side.change_result(index, prefix == "match-more")
                    }
                }
                "goto" => {
                    if let Ok(p) = v.parse() {
                        self.goto(p, w, cx)
                    }
                }
                "open" | "location" => self.open_path(PathBuf::from(v), w, cx),
                "loc-pin" | "loc-unpin" | "loc-remove" => {
                    let path = Path::new(v);
                    let result = if prefix == "loc-remove" {
                        storage::remove_recent(path)
                    } else {
                        storage::set_pinned(path, prefix == "loc-pin")
                    };
                    if let Err(e) = result {
                        self.notify(e.to_string())
                    }
                    self.menu_state = 0;
                    self.location_menu();
                }
                "loc-sort" => {
                    if v == "Group" {
                        self.prefs
                            .set("groupFolders", !self.prefs.on("groupFolders"));
                    } else if self.prefs.get("sort") == v {
                        self.prefs.set("reverse", !self.prefs.on("reverse"));
                    } else if matches!(v, "Natural" | "Name" | "Modified" | "Created") {
                        self.prefs.set("sort", v);
                        self.prefs.set("reverse", false);
                    }
                    self.apply_prefs(w, cx);
                    self.location_menu()
                }
                "pin" | "unpin" | "forget-location" => {
                    let path = Path::new(v);
                    let result = if prefix == "forget-location" {
                        storage::remove_recent(path)
                    } else {
                        storage::set_pinned(path, prefix == "pin")
                    };
                    if let Err(err) = result {
                        self.notify(err.to_string())
                    } else {
                        self.menu_state = 0;
                        self.recent_folders();
                    }
                }
                "import" => self.import_file(PathBuf::from(v), w, cx),
                "check" => {
                    if !self.doc.readonly
                        && let Ok(p) = v.parse()
                    {
                        self.toggle_task(p);
                        self.changed(true, w, cx)
                    }
                }
                "side" | "fold" => {
                    if let Ok(i) = v.parse() {
                        self.side_select(i, prefix == "fold", w, cx)
                    }
                }
                "category" => {
                    if let Ok(i) = v.parse() {
                        self.category = i;
                        self.settings_scroll = 0.;
                        self.set_field(FILTER, "");
                        self.field = None
                    }
                }
                "theme" => {
                    let key = if self.system_dark && self.prefs.on("follow") {
                        "darkTheme"
                    } else {
                        "theme"
                    };
                    self.prefs.set(key, v);
                    self.apply_prefs(w, cx)
                }
                "unit" => {
                    self.prefs.set("unit", v);
                    self.overlay.stats = false;
                    self.apply_prefs(w, cx)
                }
                "image-pref" if self.settings => self.image_pref_action(v, w, cx),
                "line-break" => self.line_break_choices(v),
                "pref" => self.setting_click(v, w, cx),
                "syntax" if !self.settings => self.syntax_action(v),
                "general" if self.settings => self.general_action(v, w, cx),
                "help" => {
                    if let Some(s) = SETTINGS.iter().find(|s| s.key == v) {
                        let (en, zh) = match v {
                            "launch" => (
                                "Choose a blank document, a custom folder or the last session. Session restoration uses recent file history.",
                                "可以新建空白文稿、打开指定文件夹或恢复上次的窗口。恢复窗口需要开启最近使用记录。",
                            ),
                            "saveOnSwitch" => (
                                "Save the open document before selecting another file in the sidebar. Untitled documents still ask where to save.",
                                "在侧边栏切换文件前先保存当前文稿。未命名文稿仍会询问存储位置。",
                            ),
                            "recent" => (
                                "Remember opened documents and folders locally. Clear the list with the button below.",
                                "在本机记录打开过的文稿和文件夹。可使用下方按钮清空记录。",
                            ),
                            "autoSave" => (
                                "Save named files after a pause in typing. External edits pause automatic saving.",
                                "暂停输入后保存已有路径的文稿。检测到外部修改时暂停自动保存。",
                            ),
                            "recovery" => (
                                "Keep an independent local copy of unsaved edits and restore it after an interrupted session.",
                                "在本机独立保存尚未写入文件的更改，意外退出后恢复。",
                            ),
                            "online" => (
                                "Allow http and https images linked by the current document. Local resources work offline.",
                                "允许加载文稿引用的 HTTP 和 HTTPS 图片，本地资源可离线使用。",
                            ),
                            "ctrlLink" => (
                                "Hold Command while clicking to follow a link. Ordinary clicks edit its text.",
                                "按住 Command 点击打开链接，直接点击编辑文字。",
                            ),
                            "follow" => (
                                "Switch between light and dark themes with the macOS appearance.",
                                "根据 macOS 的外观设置切换浅色和深色主题。",
                            ),
                            "autoLinks" => (
                                "Turn recognizable web and email addresses into links. Markdown links remain available in either mode.",
                                "将网址和邮箱地址识别为可点击的链接。此选项不影响显式 Markdown 链接。",
                            ),
                            "strict" => (
                                "Use ASCII punctuation for heading, link, task, and quote markers.",
                                "标题、链接、任务和引用等标记仅使用半角标点。",
                            ),
                            "images" => (
                                "Choose how to handle dropped or pasted images. Local and online image rules are independent. A document can specify a folder or request upload in its YAML header.",
                                "选择拖放或粘贴图片时的处理方式。可单独指定本地与网络图片。文稿可在 YAML 头部指定复制目录或请求上传。",
                            ),
                            "dotSlash" => (
                                "Add ./ before paths in the document’s folder. Parent and absolute paths are unchanged.",
                                "给当前目录下的图片路径加上 ./ 前缀。上级目录和绝对路径保持不变。",
                            ),
                            "relative" => (
                                "Save your document before inserting images to make relative paths portable. Absolute paths are used when a base directory is unavailable.",
                                "先保存文稿再插入图片，可以使用相对路径。无法确定所在目录时使用绝对路径。",
                            ),
                            "encodeImage" => (
                                "Encode spaces and special characters in image addresses to keep links compatible with other Markdown editors.",
                                "自动对空格和特殊符号进行转义，便于其他 Markdown 程序读取图片。",
                            ),
                            "imageService" => (
                                "Pick a service and install its application or command. Testing sends two generated samples to that service. Uploads can be visible to others.",
                                "先安装并配置选中的图床程序。验证时会发送两张临时生成的示例图片。上传后图片可能对其他人可见。",
                            ),
                            "smartMode" => (
                                "Convert punctuation on input to save the replacements, or when rendering to keep the source unchanged.",
                                "输入时转换会把标点写入文件，渲染时转换则保留源码。",
                            ),
                            "smartQuotes" => (
                                "Turn straight single and double quotes into matching opening and closing marks outside code.",
                                "在代码之外自动匹配左右单引号和双引号。",
                            ),
                            "remap" => (
                                "Recognize full-width Markdown punctuation during parsing. Strict mode disables this feature.",
                                "解析时识别全角 Markdown 标记。严格模式会禁用此功能。",
                            ),
                            "codeAutoTab" => (
                                "Select code and press Shift+Tab to adjust indentation. Outside a code block this key decreases indentation.",
                                "选中代码后按 Shift+Tab 自动调整缩进。在代码块外，此快捷键会减少缩进。",
                            ),
                            "codeApply" => (
                                "Choose whether to fill in a language for fenced code you type, code blocks inserted by menu, or both.",
                                "选择输入围栏标记、通过菜单或快捷键插入代码块时是否使用默认语言。",
                            ),
                            "physics" => (
                                r"The physics extension adds commands such as \qty and \bra and changes the meaning of some existing commands.",
                                r"physics 扩展提供 \qty 和 \bra 等命令，也会改变部分现有命令的含义。",
                            ),
                            "mathLines" => (
                                "Use line breaks in multi-line equations without entering an aligned environment.",
                                "多行公式可以直接换行，无需另写 aligned 环境。",
                            ),
                            "mathNumber" => (
                                "Number all displayed equations, only AMS environments, or none. Use \\label and \\ref for references.",
                                "可为全部行间公式编号，或只对 AMS 环境编号。使用 \\label 和 \\ref 进行引用。",
                            ),
                            "mathHTML" => (
                                "Choose a rendered graphic, TeX source, or semantic MathML for unstyled HTML. This option does not change PDF output.",
                                "无样式 HTML 可使用渲染图、TeX 源码或 MathML 结构。此选项不影响 PDF。",
                            ),
                            "firstIndent" => (
                                "Indent the first line of text paragraphs by two characters. Saved Markdown remains unchanged.",
                                "将正文段落首行缩进两个字符，保留原始 Markdown。",
                            ),
                            "preserve" => (
                                "Single line breaks can be displayed in the editor and exported independently. Two trailing spaces or a backslash force a break.",
                                "可分别控制编辑和导出时的单个换行。行末两个空格或反斜杠可强制换行。",
                            ),
                            "pdfOutline" => (
                                "Use headings to build a nested outline in exported PDF documents.",
                                "使用各级标题在导出的 PDF 中生成分级书签。",
                            ),
                            _ => (
                                "Insert matching closing punctuation while typing outside code blocks.",
                                "在代码块外输入左括号或引号时自动补全另一半。",
                            ),
                        };
                        self.prompt(
                            "info",
                            self.tr(s.en, s.zh),
                            self.tr(en, zh),
                            &[],
                            self.tr("OK", "好"),
                            "",
                        )
                    }
                }
                "set" => {
                    if let Some((key, val)) = v.split_once(':') {
                        self.prefs.set(key, val);
                        self.apply_prefs(w, cx)
                    }
                }
                "quick" => {
                    if let Ok(i) = v.parse::<usize>()
                        && let Some(path) = self.overlay.candidates.get(i).cloned()
                    {
                        self.stop_quick();
                        self.open_path(path, w, cx)
                    }
                }
                "correct" => {
                    self.doc.replace(self.spelling.word(&self.doc), v);
                    self.changed(true, w, cx)
                }
                "emoji" => {
                    let p = self.doc.cursor();
                    let s = self.doc.slice(self.doc.current().start..p);
                    if let Some((_, query)) = s.rsplit_once(':') {
                        self.doc.replace(p - query.len()..p, &format!("{v}:"));
                        self.changed(true, w, cx)
                    }
                }
                "restore" => self.prompt(
                    id,
                    self.tr("Restore This Version?", "恢复该版本？"),
                    self.tr("You can undo the change.", "可通过撤销恢复当前内容。"),
                    &[],
                    self.tr("Restore", "恢复"),
                    "",
                ),
                _ => (),
            }
            return;
        }
        if self.settings
            && !matches!(
                id,
                "new"
                    | "new-window"
                    | "open"
                    | "folder"
                    | "close"
                    | "quit"
                    | "themes"
                    | "shortcuts-setup"
                    | "themes-gallery"
                    | "open_support"
                    | "open_images"
                    | "test_uploader"
                    | "reset"
                    | "clear_recent"
                    | "preferences"
                    | "check-update"
                    | "about"
                    | "hide"
                    | "showall"
                    | "hideothers"
                    | "fullscreen"
                    | "minimize"
                    | "zoom-window"
                    | "all"
                    | "emoji"
            )
        {
            return;
        }
        self.preferred = None;
        match id {
            "preferences" => self.new_window(Start::Settings, false, w, cx),
            "settings-images" | "settings-export" => self.new_window(
                Start::SettingsAt(if id == "settings-images" { 2 } else { 4 }),
                false,
                w,
                cx,
            ),
            "quit" => request_quit(cx),
            "close" => {
                self.pending = Some(Pending::Close);
                self.approve_transition(w, cx)
            }
            "share" => self.share_document(w),
            "save" | "save-as" => self.save_document(id == "save-as", w, cx),
            "utf8-copy" => {
                let title = self.title();
                let name = Path::new(&title)
                    .file_stem()
                    .and_then(|v| v.to_str())
                    .unwrap_or("Document");
                self.panel(id, Some(&format!("{name}-utf8.md")), w)
            }
            "save-all" => cx.defer(|app| {
                for h in app
                    .windows()
                    .into_iter()
                    .filter_map(|h| h.downcast::<Editor>())
                {
                    let _ = h.update(app, |e, w, cx| {
                        if e.doc.dirty() {
                            e.save_document(false, w, cx)
                        }
                    });
                }
            }),
            "new" | "new-window" | "new-tab" => {
                self.new_window(Start::Blank, id == "new-tab", w, cx)
            }
            "duplicate" => self.new_window(Start::Text(self.doc.source()), false, w, cx),
            "reopen" => {
                if let Some(p) = cx
                    .global_mut::<Runtime>()
                    .closed
                    .pop()
                    .or_else(|| storage::recent().into_iter().find(|p| p.is_file()))
                {
                    self.new_window(Start::Path(p), false, w, cx)
                }
            }
            "open" | "folder" | "import" | "image-local" => self.panel(id, None, w),
            "quick" => self.start_quick(w, cx),
            "move" => self.panel("move", Some(&self.title()), w),
            "reload" => {
                self.pending = Some(Pending::Reload);
                self.approve_transition(w, cx)
            }
            "history" => self.browse_versions(w),
            "reveal" | "copy-path" | "side-reveal" | "side-copy" | "side-open" => {
                let path = if id.starts_with("side-") {
                    self.context_path.clone()
                } else {
                    self.file.path.clone()
                };
                if let Some(p) = path {
                    match id {
                        "side-copy" | "copy-path" => mac::clipboard(&p.to_string_lossy(), None),
                        "side-open" => self.new_window(Start::Path(p), false, w, cx),
                        _ => {
                            mac::call("reveal", json!({"path":p}));
                        }
                    }
                }
            }
            "new-file" | "new-folder" | "rename" | "side-rename" => {
                let path = if id == "rename" {
                    &self.file.path
                } else {
                    &self.context_path
                };
                if self.file.folder.is_none() && id == "new-file" {
                    self.new_window(Start::Blank, false, w, cx);
                    return;
                }
                let name = if id.contains("rename") {
                    path.as_deref().map(storage::name).unwrap_or_default()
                } else if id == "new-folder" {
                    self.tr("New Folder", "新建文件夹").into()
                } else {
                    format!(
                        "{}.{}",
                        self.tr("Untitled", "未命名"),
                        self.prefs.get("extension")
                    )
                };
                let title = match id {
                    "new-file" => self.tr("New File", "新建文件"),
                    "new-folder" => self.tr("New Folder", "新建文件夹"),
                    _ => self.tr("Rename", "重命名"),
                };
                self.prompt(id, title, "", &[("", &name)], self.tr("OK", "确定"), "")
            }
            "side-trash" => {
                if let Some(p) = self.context_path.clone() {
                    self.prompt(
                        id,
                        self.tr("Move to Trash?", "移到废纸篓？"),
                        &p.to_string_lossy(),
                        &[],
                        self.tr("Move", "移入"),
                        "",
                    )
                }
            }
            "clear_recent" => self.prompt(
                id,
                self.tr("Clear Recent Files?", "清除最近打开的文件？"),
                "",
                &[],
                self.tr("Clear", "清除"),
                if storage::pinned().is_empty() {
                    ""
                } else {
                    self.tr("Also Clear Pinned", "同时清除固定目录")
                },
            ),
            "reset" => self.prompt(
                id,
                self.tr("Reset Preferences?", "恢复默认设置？"),
                "",
                &[],
                self.tr("Reset", "重置"),
                "",
            ),
            "test_uploader" => self.prompt(
                id,
                self.tr("Test Image Uploader?", "验证图片上传选项？"),
                self.tr(
                    "This will send two generated sample images to the selected service.",
                    "将通过所选服务上传两张临时生成的测试图片。",
                ),
                &[],
                self.tr("Upload", "上传"),
                "",
            ),
            "shortcuts-setup" => self.general_action("shortcuts", w, cx),
            "themes-gallery" => self.general_action("gallery", w, cx),
            "themes" | "open_support" | "open_images" => {
                let root = match id {
                    "themes" => storage::root().join("Themes"),
                    "open_images" => self.image_dir(),
                    _ => storage::root(),
                };
                match std::fs::create_dir_all(&root) {
                    Ok(()) => mac::open(&root),
                    Err(e) => self.notify(e.to_string()),
                }
            }
            "recovered" => {
                self.notify(self.tr("Recovered an unsaved document", "已恢复未保存的文稿"))
            }
            "fullscreen" => w.toggle_fullscreen(),
            "zoom-window" => w.zoom_window(),
            "emoji" => w.show_character_palette(),
            "switch-doc" => {
                let current = w.window_handle();
                cx.defer(move |app| {
                    let windows: Vec<_> = app
                        .windows()
                        .into_iter()
                        .filter_map(|h| h.downcast::<Editor>())
                        .filter(|h| h.read(app).is_ok_and(|ui| !ui.settings))
                        .collect();
                    if !windows.is_empty() {
                        let next = windows
                            .iter()
                            .position(|h| h.window_id() == current.window_id())
                            .map_or(0, |n| (n + 1) % windows.len());
                        let _ = windows[next].update(app, |_, w, _| w.activate_window());
                    }
                });
            }
            "check-update" => self.start_update_check(true, w),
            "minimize" | "all" | "tabs" | "nexttab" | "prevtab" | "movetab" | "mergetabs"
            | "hide" | "hideothers" | "showall" | "about" => {
                mac::invoke(Some(w), "cmd", json!({"cmd":id}));
            }
            "plain-compare" => {
                let from_source = self.modes.source;
                if from_source {
                    self.command("source", w, cx);
                }
                self.open_plain_compare(from_source);
            }
            "source" => {
                if let Some(selection) = self.close_plain_for_source(w) {
                    // Entering comparison from source can leave a scroll anchor pending.
                    self.selection_to_restore = None;
                    self.doc.select(selection);
                    self.changed(false, w, cx);
                } else {
                    self.anchor_scroll();
                }
                self.modes.source = !self.modes.source;
                self.doc.missing_cell = None;
                if !self.modes.source && self.doc.sel.empty() {
                    self.doc
                        .to(self.doc.content_position(self.doc.cursor()), false)
                }
                self.layout_dirty = true;
                self.field = None
            }
            "focus" => {
                self.modes.focus = !self.modes.focus;
                self.layout_dirty = true
            }
            "writer" => {
                self.modes.writer = !self.modes.writer;
                self.layout_dirty = true;
                self.need_caret = true
            }
            "readonly" => {
                self.doc.readonly = !self.doc.readonly;
                self.layout_dirty = true
            }
            "showBr" | "preserve" | "relaxed" | "toolbar" | "number-code" | "wrap-code"
            | "smartQuotes" | "smartDash" | "last-line" | "spell" | "top" | "grammar"
            | "autocorrect" | "textReplacement" | "statusbar" | "firstIndent" | "magnify" => {
                let key = match id {
                    "relaxed" => "strict",
                    "number-code" => "codeNumbers",
                    "wrap-code" => "codeWrap",
                    "last-line" => "finalNewline",
                    _ => id,
                };
                self.prefs.set(key, !self.prefs.on(key));
                self.apply_prefs(w, cx);
                if key == "toolbar" && !self.prefs.on(key) {
                    self.notify(self.tr(
                        "Toolbar hidden. Restore it in View → Toolbar.",
                        "工具栏已隐藏。可从「显示 → 工具栏」重新打开。",
                    ));
                }
                if key == "top" {
                    mac::invoke(Some(w), "top", json!({"on":self.prefs.on("top")}));
                }
            }
            "statistics" => {
                self.overlay.stats = !self.overlay.stats;
                self.overlay.stats_bottom =
                    self.prefs.on("statusbar") && self.mouse.1 >= self.view.bottom();
            }
            "zoom-in" => self.zoom(self.modes.zoom + 0.1),
            "zoom-out" => self.zoom(self.modes.zoom - 0.1),
            "actual" => self.zoom(1.0),
            "sidebar" => {
                self.side.open = !self.side.open;
                self.side.pending_keys.clear();
                self.side.refresh = true;
                self.field = None;
                self.side.keyboard = false
            }
            "outline" | "articles" | "files" | "search" => {
                self.switch_side(match id {
                    "files" => SideKind::Files,
                    "articles" => SideKind::Articles,
                    "search" => SideKind::Search,
                    _ => SideKind::Outline,
                });
                if matches!(id, "files" | "articles") && self.file.folder.is_some() {
                    self.side.keyboard = true;
                    self.side.reveal = true;
                }
            }
            "flat-outline" | "fold-outline" => {
                self.prefs.set("collapsible", id == "fold-outline");
                self.side.folded.clear();
                self.apply_prefs(w, cx)
            }
            "side-expand" => {
                self.side.folded.clear();
                self.side.refresh = true
            }
            "highlight-current" => {
                self.side.folded.clear();
                self.switch_side(SideKind::Outline);
                self.side.reveal = true
            }
            "outline-popover" => self.outline_popover(),
            "reveal-sidebar" => {
                let kind = match self.side.kind {
                    SideKind::Search => self.side.previous_kind,
                    mode => mode,
                };
                self.reveal_document(if kind == SideKind::Articles {
                    kind
                } else {
                    SideKind::Files
                });
            }
            "reveal-tree" | "reveal-articles" => self.reveal_document(if id == "reveal-tree" {
                SideKind::Files
            } else {
                SideKind::Articles
            }),
            "properties" | "side-info" => self.properties(id == "side-info"),
            "side-mode" => {
                self.popup_menu(&["outline", "articles", "files", "-", "search", "sidebar"])
            }
            "folder-menu" => self.side_menu("", cx),
            "locations" => self.location_menu(),
            "location-close" => self.overlay.popup = None,
            "root-new" => {
                self.context_path = self.file.folder.clone();
                self.command("new-file", w, cx);
            }
            "root-reveal" => {
                if let Some(root) = &self.file.folder {
                    mac::call("reveal", json!({"path":root}));
                }
            }
            "root-refresh" => {
                self.side.refresh = true;
                self.last_sidebar_check = Instant::now();
            }
            "recent-folders" => self.recent_folders(),
            "side-undo" => self.undo_file(w, cx),
            "side-copy-file" => self.copy_tree_item(),
            "side-paste-files" => self.paste_tree_items(w, cx),
            "side-move-to" | "side-copy-to" => {
                self.choose_tree_destination(id == "side-copy-to", w)
            }
            "side-duplicate" => self.duplicate_sidebar_file(),
            "sort-menu" => self.popup_menu_options(),
            "side-collapse" => {
                if self.side.kind == SideKind::Outline {
                    self.side.folded = self.doc.index.outline().into_iter().map(|t| t.0).collect()
                } else {
                    self.side.expanded.clear()
                }
                self.side.refresh = true
            }
            "folder-case" | "folder-words" | "folder-regex" => {
                let f = &mut self.side.options;
                let flag = match id {
                    "folder-case" => &mut f.case,
                    "folder-regex" => &mut f.regex,
                    _ => &mut f.words,
                };
                *flag = !*flag;
                self.side.pending_keys.clear();
                self.side.items.clear();
                self.side.refresh = true;
                self.side.index = None;
                self.side.scroll = 0.;
                self.side.keyboard = false;
                self.field = Some(SIDE);
            }
            "side-filter" => {
                self.side.keyboard = false;
                self.side.search = true;
                self.select_field(SIDE)
            }
            "side-clear" => {
                self.side.keyboard = false;
                self.side.pending_keys.clear();
                self.side.search = false;
                self.side.refresh = true;
                self.field = None;
                if self.side.kind == SideKind::Search {
                    self.switch_side(self.side.previous_kind)
                }
            }
            "list-menu" => self.popup_menu(&[
                "bullet",
                "ordered",
                "task",
                "task-menu",
                "-",
                "indent",
                "outdent",
                "-",
                "remove-block",
            ]),
            "more-menu" => self.popup_menu(&[
                "insert-menu",
                "code-block",
                "math-block",
                "rule",
                "toc",
                "-",
                "underline",
                "strike",
                "highlight",
                "image-local",
                "-",
                "toolbar",
                "preferences",
            ]),
            "find" | "replace" | "next" | "prev" | "case" | "words" | "regex" | "use-selection"
            | "replace-one" | "replace-all" => {
                let p = self.doc.revision;
                self.find_action(id);
                if p != self.doc.revision {
                    self.side.refresh = true;
                    self.stats_version.0 = u64::MAX;
                    w.notify_text_input_changed(&self.focus)
                }
            }
            "find-options" => {
                let mut choices = vec![];
                for (id, en, zh, checked) in [
                    ("case", "Match Case", "区分大小写", self.search.case),
                    ("words", "Whole Words", "全字匹配", self.search.words),
                    (
                        "regex",
                        "Regular Expression",
                        "正则表达式",
                        self.search.regex,
                    ),
                ] {
                    let mut c = Choice::new(id, self.tr(en, zh), "");
                    c.checked = checked;
                    choices.push(c);
                }
                self.popup(choices, self.mouse)
            }
            "find-mode" => {
                let mut choices = Vec::new();
                for (id, en, zh, checked) in [
                    ("mode-find", "Search", "查找", !self.search.replace),
                    (
                        "mode-replace",
                        "Search and Replace",
                        "查找与替换",
                        self.search.replace,
                    ),
                ] {
                    let mut item = Choice::new(id, self.tr(en, zh), "");
                    item.checked = checked;
                    choices.push(item)
                }
                self.popup(
                    choices,
                    (
                        self.view.x + 14.,
                        self.view.y - if self.search.replace { 34. } else { 3. },
                    ),
                )
            }
            "mode-find" | "mode-replace" | "toggle-replace" => {
                self.search.replace = if id == "toggle-replace" {
                    !self.search.replace
                } else {
                    id == "mode-replace"
                };
                if self.field.is_none() || !self.search.replace && self.field == Some(REPLACE) {
                    self.select_field(FIND)
                }
                self.need_caret = true;
            }
            "selection" => self.need_caret = true,
            "line-jump" => self.prompt(
                id,
                self.tr("Go to Line", "跳转到行"),
                "",
                &[("", &(self.doc.line(self.doc.cursor()) + 1).to_string())],
                self.tr("Go", "跳转"),
                "",
            ),
            "lf" | "crlf" if !self.doc.readonly => {
                self.doc.change_eol(id == "crlf");
                self.changed(true, w, cx)
            }
            "figure-png" | "figure-jpg" | "figure-svg" => {
                if let Some((_, _, name)) = self.current_figure() {
                    let file = format!("{name}.{}", &id[7..]);
                    self.panel(id, Some(&file), w)
                }
            }
            "math-copy" | "copy-tex" | "copy-mathml" | "math-image" | "delete-math" => {
                self.math_action(id, w, cx)
            }
            "indent-code" | "indent-selection" | "delete-code" => self.code_action(id, w, cx),
            "math-refresh" | "image-reload" => {
                self.media.clear();
                self.layout_dirty = true
            }
            "learn" | "unlearn" | "ignore-word" => {
                let word = self.doc.slice(self.spelling.word(&self.doc));
                if word.chars().any(char::is_alphabetic) {
                    mac::call(id, json!({"word":word,"tag":self.spelling.tag()}));
                    self.spelling.invalidate();
                    cx.notify();
                }
            }
            "check-spelling" => self.check_spelling(true, w, cx),
            "speak" | "stop-speak" | "pause-speak" => {
                mac::call(
                    id,
                    json!({"text":if self.doc.sel.empty(){crate::export::plain(&self.doc.source())}else{self.doc.selected()}}),
                );
            }
            "title-options" => self.title_choices(false),
            "look-up" => {
                self.lookup(self.doc.cursor(), w, cx);
                if let Some(pop) = self.overlay.popup.as_mut() {
                    pop.keyboard = true;
                }
            }
            "share-selection" => self.run_service(w, id),
            "web-search" if !self.active().sel.empty() => {
                let query = url::form_urlencoded::Serializer::new(String::new())
                    .append_pair("q", self.active().selected().trim())
                    .finish();
                mac::browse(&format!("https://www.google.com/search?{query}"));
            }
            "edit-link" if !self.doc.readonly => {
                if let Some((_, label, url)) = self.editable_link() {
                    self.prompt(
                        id,
                        self.tr("Edit Link", "编辑链接"),
                        "",
                        &[
                            (self.tr("Link Text", "链接文字"), &label),
                            (self.tr("Address", "地址"), &url),
                        ],
                        self.tr("Apply", "应用"),
                        "",
                    )
                }
            }
            "unlink" if !self.doc.readonly => {
                self.set_link(None);
                self.changed(true, w, cx)
            }
            "open-link" | "copy-link" => {
                if let Some(link) = self.local_link(self.doc.cursor()) {
                    if id == "copy-link" {
                        mac::clipboard(&link, None)
                    } else {
                        self.open_link(&link, w, cx)
                    }
                }
            }
            "guide" | "reference" | "shortcuts" | "licenses" => self.new_window(
                Start::Guide(crate::help::article(id, &self.prefs)),
                false,
                w,
                cx,
            ),
            "image-global" | "image-document-upload" if !self.doc.readonly => {
                let before = self.doc.revision;
                self.set_document_upload(id == "image-document-upload");
                self.changed(before != self.doc.revision, w, cx);
            }
            "image-root" | "image-copy-folder" if !self.doc.readonly => self.spawn_job(
                w,
                id,
                "openPanel",
                json!({"folder":true,"dir":self.file.folder}),
            ),
            "image-open-file" | "image-delete" | "image-size" | "image-copy" | "image-all"
            | "upload-one" | "upload-all" | "image-open" | "copy-file-image" | "image-syntax"
            | "image-markdown" | "image-html" | "image-rename" | "move-images-all"
            | "image-trash" => self.image_action(id, w, cx),
            _ if id.starts_with("export-") || matches!(id, "page-setup" | "print") => {
                self.export_action(id, w, cx)
            }
            _ => {
                let before = self.doc.revision;
                let into = self.doc.sel.range();
                let rest = self.doc.len() - into.end;
                if self.formatting(id) {
                    if id == "image" && before != self.doc.revision {
                        self.inserted_remote_images(
                            into.start..self.doc.len().saturating_sub(rest),
                            w,
                            cx,
                        );
                    }
                    self.changed(before != self.doc.revision, w, cx)
                }
            }
        }
    }
    fn popup_menu_options(&mut self) {
        let mut options = vec![];
        for (v, zh) in [
            ("Name", "名称"),
            ("Natural", "自然顺序"),
            ("Modified", "修改时间"),
            ("Created", "创建时间"),
        ] {
            let mut c = Choice::new(&format!("set:sort:{v}"), self.tr(v, zh), "");
            c.checked = self.prefs.get("sort") == v;
            options.push(c);
        }
        options.push(Choice::separator());
        let mut group = Choice::new(
            "pref:groupFolders",
            self.tr("Group by Folder", "按文件夹分组"),
            "",
        );
        group.checked = self.prefs.on("groupFolders");
        options.push(group);
        let mut c = Choice::new("pref:reverse", self.tr("Reverse Order", "倒序排列"), "");
        c.checked = self.prefs.on("reverse");
        options.push(c);
        self.popup(options, self.mouse)
    }
}
