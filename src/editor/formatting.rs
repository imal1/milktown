use super::*;
use crate::markdown::*;
fn prefix_inline(id: &str) -> Option<(&'static str, &'static str, u32)> {
    Some(match id {
        "bold" => ("**", "**", BOLD),
        "italic" => ("*", "*", ITALIC),
        "underline" => ("<u>", "</u>", UNDER),
        "code" => ("`", "`", INLINE_CODE),
        "math" => ("$", "$", MATH),
        "strike" => ("~~", "~~", STRIKE),
        "highlight" => ("==", "==", MARK),
        "sup" => ("^", "^", SUP),
        "sub" => ("~", "~", SUB),
        "comment" => ("<!-- ", " -->", COMMENT),
        _ => return None,
    })
}
impl Editor {
    pub(super) fn group_bounds(&self) -> Range<usize> {
        self.doc.paragraph()
    }
    pub(super) fn block(&mut self, text: &str, caret: usize) {
        let d = &mut self.doc;
        let e = d.eol;
        let sel = d.sel.range();
        let start = if d.line_bounds(d.line(sel.start)).start == sel.start {
            ""
        } else {
            e
        };
        let end = if d.line_bounds(d.line(sel.end)).end == sel.end {
            ""
        } else {
            e
        };
        d.insert(&format!("{start}{text}{end}"));
        d.to(sel.start + start.len() + caret.min(text.len()), false)
    }
    pub(super) fn toggle_task(&mut self, pos: usize) {
        if pos >= self.doc.len() {
            return;
        }
        let r = pos..pos + 1;
        let checked = self.doc.slice(r.clone()) == " ";
        let sel = self.doc.sel;
        self.doc.replace(r, if checked { "x" } else { " " });
        self.doc.select(sel)
    }
    pub(super) fn editable_link(&self) -> Option<(Range<usize>, String, String)> {
        if self.field.is_some() {
            return None;
        }
        let p = self.doc.cursor();
        let line = &self.doc.index.lines[self.doc.line(p)];
        let m = line.marks.iter().find(|m| {
            m.flags & (LINK | IMAGE) == LINK
                && m.outer.start <= p - line.start
                && p - line.start <= m.outer.end
        })?;
        let (outer, inner) = m.ranges(line);
        Some((outer, self.doc.slice(inner), m.value.clone()))
    }
    pub(super) fn set_link(&mut self, link: Option<(&str, &str)>) {
        if let Some((outer, label, _)) = self.editable_link() {
            let text = if let Some((title, dest)) = link {
                let dest = dest
                    .trim()
                    .replace(' ', "%20")
                    .replace('(', "%28")
                    .replace(')', "%29");
                let title = title.replace("\\]", "]").replace(']', "\\]");
                format!("[{title}]({dest})")
            } else {
                label
            };
            self.doc.replace(outer, &text)
        }
    }
    pub(super) fn code_language(&self) -> Option<(Range<usize>, String)> {
        let n = self.doc.index.group(self.doc.line(self.doc.cursor())).start;
        let l = &self.doc.index.lines[n];
        let Kind::FenceStart(lang) = &l.kind else {
            return None;
        };
        let s = l
            .raw
            .trim_start()
            .trim_start_matches(['`', '~'])
            .trim_start();
        Some((l.end() - s.len()..l.end(), lang.clone()))
    }
    pub(super) fn formatting(&mut self, id: &str) -> bool {
        if self.field.is_some() || self.input_blocked() {
            return false;
        }
        if let Some((l, r, flag)) = prefix_inline(id) {
            self.doc.toggle_inline(flag, l, r);
            return true;
        }
        let op = match id {
            "row-before" => Some(TableOp::RowBefore),
            "row-after" => Some(TableOp::RowAfter),
            "col-before" => Some(TableOp::ColBefore),
            "col-after" => Some(TableOp::ColAfter),
            "row-delete" => Some(TableOp::DeleteRow),
            "col-delete" => Some(TableOp::DeleteCol),
            "row-up" => Some(TableOp::Up),
            "row-down" => Some(TableOp::Down),
            "col-left" => Some(TableOp::Left),
            "col-right" => Some(TableOp::Right),
            "align-left" => Some(TableOp::Alignment(Align::Left)),
            "align-right" => Some(TableOp::Alignment(Align::Right)),
            "align-center" => Some(TableOp::Alignment(Align::Center)),
            "pretty" => Some(TableOp::Prettify),
            "table-delete" => Some(TableOp::Remove),
            "select-cell" => Some(TableOp::SelectCell),
            "select-row" => Some(TableOp::SelectRow),
            _ => None,
        };
        if let Some(op) = op {
            Table::apply(&mut self.doc, op);
            return true;
        }
        let d = &mut self.doc;
        let l = &d.index.lines[d.line(d.cursor())];
        let e = d.eol;
        match id {
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "h-up" | "h-down" | "paragraph"
            | "remove-block" => d.heading_syntax(
                |h| match id {
                    "h-up" if h == 0 => 6,
                    "h-up" => h.saturating_sub(1).max(1),
                    "h-down" => (h + 1) % 7,
                    "paragraph" | "remove-block" => 0,
                    _ => id[1..].parse().unwrap_or(0),
                },
                self.prefs.get("headingStyle").starts_with("setext"),
            ),
            "indent" | "outdent" => {
                d.indent(id == "outdent", self.prefs.indent_size(l.kind.code()))
            }
            "bullet" | "ordered" | "task" | "quote" => {
                let style = match id {
                    "ordered" => ListStyle::Ordered,
                    "task" => ListStyle::Task,
                    "quote" => ListStyle::Quote,
                    _ => ListStyle::Bullet,
                };
                d.list_syntax(
                    style,
                    self.prefs.get("bullet"),
                    self.prefs.get("orderedStyle") == "One",
                )
            }
            "mark-done" | "mark-todo" => d.task_status(Some(id == "mark-done")),
            "toggle-task" => {
                if d.sel.empty() && !ListStyle::Task.matches(l) {
                    d.list_style(ListStyle::Task, self.prefs.get("bullet"))
                } else {
                    d.task_status(None)
                }
            }
            "html-block" => {
                let s = format!("<div>{e}{}{e}</div>", d.selected());
                self.block(&s, 5 + e.len())
            }
            "code-block" | "math-block" => {
                if id == "math-block" && l.kind == Kind::MathSingle {
                    if let Some((outer, inner, _)) = self.formula() {
                        let value = self.doc.slice(inner);
                        self.doc.replace(outer, &value)
                    }
                } else if (id == "code-block" && l.kind.code())
                    || (id == "math-block"
                        && matches!(l.kind, Kind::Math | Kind::MathStart | Kind::MathEnd))
                {
                    if let Some(text) = self.fence_text() {
                        let range = self.group_bounds();
                        let body = self.doc.slice(text);
                        self.doc.replace(range, &body)
                    }
                } else {
                    let selected = d.selected();
                    let fence = if id == "code-block" {
                        let width = selected
                            .lines()
                            .map(|line| {
                                line.trim_start().bytes().take_while(|&b| b == b'`').count()
                            })
                            .max()
                            .unwrap_or(0);
                        "`".repeat((width + 1).max(3))
                    } else {
                        "$$".to_string()
                    };
                    let lang = if id == "code-block" {
                        self.prefs.code_language(false)
                    } else {
                        ""
                    };
                    let s = format!("{fence}{lang}{e}{selected}{e}{fence}");
                    self.block(&s, fence.len() + lang.len() + e.len())
                }
            }
            "rule" => {
                let start = d.sel.range().start;
                let n = d.line(start);
                let before = if d.line_bounds(n).start < start
                    || (n > 0 && d.index.lines[n - 1].kind == Kind::Plain)
                {
                    e
                } else {
                    ""
                };
                // A leading triple dash can be mistaken for the start of YAML.
                let rule = if start == 0 { "***" } else { "---" };
                let text = format!("{before}{rule}{e}");
                self.block(&text, text.len());
            }
            "toc" => self.block(&format!("[TOC]{e}"), 5 + e.len()),
            "yaml" => {
                if d.index.lines.first().is_some_and(|l| l.kind == Kind::Meta) {
                    d.to(d.line_bounds(1.min(d.lines() - 1)).start, false)
                } else {
                    d.replace(0..0, &format!("---{e}{e}---{e}"));
                    d.to(3 + e.len(), false)
                }
            }
            "link" | "image" => {
                let selected = d.selected();
                let lead = if id == "link" { "[" } else { "![" };
                let is_url = selected.starts_with("https://") || selected.starts_with("http://");
                let from_clipboard = if !is_url {
                    let value = mac::call("paste-link", json!({}));
                    value
                        .as_str()
                        .map(str::trim)
                        .filter(|s| s.len() <= 16_384 && !s.chars().any(char::is_control))
                        .and_then(|s| url::Url::parse(s).ok())
                        .filter(|url| {
                            matches!(url.scheme(), "https" | "http")
                                && url.has_host()
                                && url.username().is_empty()
                                && url.password().is_none()
                                && (id == "link" || Self::image_file(Path::new(url.path())))
                        })
                        .map(|url| url.as_str().replace('(', "%28").replace(')', "%29"))
                } else {
                    None
                };
                let s = if is_url {
                    format!("{lead}]({selected})")
                } else if let Some(url) = &from_clipboard {
                    format!("{lead}{selected}]({url})")
                } else {
                    format!("{lead}{selected}]()")
                };
                d.insert(&s);
                let p = d.cursor() - s.len();
                d.to(
                    if selected.is_empty() || is_url {
                        p + lead.len()
                    } else if from_clipboard.is_some() {
                        p + s.len()
                    } else {
                        p + s.len() - 1
                    },
                    false,
                )
            }
            "footnote" => d.footnote(),
            "link-ref" => {
                let text = d.selected();
                let s = if text.is_empty() {
                    let mut i = 1;
                    while d.index.resolve_ref(&i.to_string()).is_some() {
                        i += 1
                    }
                    i.to_string()
                } else {
                    text
                };
                let prefix = format!("[{s}]: ");
                let len = prefix.len();
                self.block(&prefix, len);
            }
            "above" | "below" => d.insert_paragraph(id == "above", self.modes.source),
            "language" => {
                if let Some((_, lang)) = self.code_language() {
                    self.set_field(LANGUAGE, &lang);
                    self.select_field(LANGUAGE);
                    self.language_suggestions.clear();
                    self.language_index = None;
                }
            }
            "clear" => d.clear_format(),
            "table" | "resize-table" => {
                let table = Table::current(d);
                let (rows, cols) = table
                    .as_ref()
                    .map(|t| (t.rows.len(), t.delim.len()))
                    .unwrap_or((3, 3));
                self.prompt(
                    if table.is_some() {
                        "resize-table"
                    } else {
                        "table"
                    },
                    if table.is_some() {
                        self.tr("Resize Table", "调整表格大小")
                    } else {
                        self.tr("Insert Table", "插入表格")
                    },
                    "",
                    &[
                        (self.tr("Columns", "列数"), &cols.to_string()),
                        (self.tr("Rows", "行数"), &rows.to_string()),
                    ],
                    self.tr("OK", "确定"),
                    "",
                )
            }
            _ if id.starts_with("alert-") => {
                let selected = d.selected().replace('\n', "\n> ");
                let text = format!("> [!{}]{e}> {selected}", &id[6..]);
                self.block(&text, text.len())
            }
            _ => return false,
        }
        true
    }
    pub(super) fn field_changed(&mut self, i: usize) {
        match i {
            FIND | REPLACE => self.find_matches(i == FIND),
            SIDE => {
                self.side.refresh = true;
                self.side.pending_keys.clear();
                self.side.keyboard = false;
                self.side.items.clear();
                self.side.index = None;
                self.side.scroll = 0.
            }
            FILTER => self.settings_scroll = 0.,
            QUICK => self.quick_matches(),
            LANGUAGE => self.language_matches(),
            _ => (),
        }
    }
    pub(super) fn find_matches(&mut self, select: bool) {
        let query = self.fields[FIND].value();
        let rep = self.fields[REPLACE].value();
        self.search.matches.clear();
        self.search.replacements.clear();
        self.search.error = false;
        if query.is_empty() {
            return;
        }
        let Some(pattern) = mac::Expression::compile(
            &query,
            self.search.regex,
            self.search.words,
            self.search.case,
        ) else {
            self.search.error = true;
            return;
        };
        let captures = (self.search.regex && (rep.contains('$') || rep.contains('\\')))
            .then_some(rep.as_str());
        let Some(out) = pattern.matches(&self.doc.source(), self.doc.len() + 1, captures) else {
            self.search.error = true;
            self.notify(self.tr(
                "Search interrupted. Try a simpler expression.",
                "查找中断，请简化正则表达式。",
            ));
            return;
        };
        self.search.matches = out.ranges;
        self.search.replacements = out.replacements;
        self.search.literal = rep;
        if select && !self.search.matches.is_empty() {
            let p = self.doc.sel.range().start;
            let i =
                self.search.matches.partition_point(|r| r.start < p) % self.search.matches.len();
            self.doc.select(self.search.matches[i].clone());
            self.layout_dirty = true;
            self.need_caret = true
        }
    }
    pub(super) fn find_action(&mut self, id: &str) {
        if self.search.visible
            && matches!(id, "find" | "replace")
            && self.search.replace == (id == "replace")
            && matches!(self.field, Some(FIND | REPLACE))
        {
            self.field = None;
            self.search.visible = false;
            self.search.matches.clear();
            self.search.replacements.clear();
            self.need_caret = true;
            return;
        }
        let last_query = !self.search.visible && matches!(id, "next" | "prev");
        if last_query {
            // The document may have changed while the find bar was closed.
            if self.fields[FIND].value().is_empty() {
                self.find_action("find");
                return;
            }
            self.find_matches(false);
        }
        let sel = self.doc.sel.range();
        let n = self.search.matches.len();
        if id == "find" || id == "replace" || id == "use-selection" {
            self.overlay.quick = false;
            self.search.visible = true;
            self.search.replace = id == "replace" || self.search.replace && id == "use-selection";
            if !sel.is_empty() && !self.doc.selected().contains('\n') {
                self.set_field(FIND, &self.doc.selected())
            }
            self.select_field(FIND);
            self.find_matches(true);
            return;
        }
        if matches!(id, "case" | "regex" | "words") {
            let toggle = match id {
                "case" => &mut self.search.case,
                "regex" => &mut self.search.regex,
                _ => &mut self.search.words,
            };
            *toggle = !*toggle;
            self.find_matches(true);
            return;
        }
        if n == 0 {
            return;
        }
        let current = self.search.matches.iter().position(|r| r == &sel);
        if id == "replace-all" && !self.doc.readonly {
            let source = self.doc.source();
            let mut text = String::with_capacity(source.len());
            let mut offset = 0;
            for (i, range) in self.search.matches.iter().enumerate() {
                let replacement = self
                    .search
                    .replacements
                    .get(i)
                    .unwrap_or(&self.search.literal);
                let Some(gap) = source.get(offset..range.start) else {
                    self.find_matches(false);
                    return;
                };
                text.push_str(gap);
                text.push_str(replacement);
                offset = range.end;
            }
            let Some(rest) = source.get(offset..) else {
                self.find_matches(false);
                return;
            };
            text.push_str(rest);
            self.doc.replace(0..self.doc.len(), &text);
            self.doc.to(sel.start, false);
            self.find_matches(false);
        } else {
            if id == "replace-one"
                && !self.doc.readonly
                && let Some(i) = current
            {
                self.doc.replace(
                    sel,
                    self.search
                        .replacements
                        .get(i)
                        .unwrap_or(&self.search.literal),
                );
                self.find_matches(true);
                return;
            }
            let i = if id == "prev" {
                self.search
                    .matches
                    .iter()
                    .rposition(|r| r.end <= sel.start && r != &sel)
                    .unwrap_or(n - 1)
            } else {
                self.search
                    .matches
                    .iter()
                    .position(|r| r.start >= sel.end && r != &sel)
                    .unwrap_or(0)
            };
            self.doc.select(self.search.matches[i].clone())
        }
        if last_query {
            self.search.matches.clear();
            self.search.replacements.clear();
        }
        self.need_caret = true;
        self.layout_dirty = true;
    }
    pub(super) fn emoji_completion(&mut self, manual: bool) {
        let p = self.doc.cursor();
        let l = &self.doc.index.lines[self.doc.line(p)];
        let s = &l.raw[..(p - l.start).min(l.raw.len())];
        let Some((before, q)) = s.rsplit_once(':') else {
            return;
        };
        if before.bytes().rev().take_while(|&b| b == b'\\').count() % 2 == 1
            || q.len() > 40
            || (!manual && q.len() < 2)
            || self.literal_context()
            || !q
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '+'))
        {
            return;
        }
        let choices: Vec<_> = emojis()
            .iter()
            .filter(|(name, _)| name.starts_with(q))
            .take(8)
            .map(|(name, g)| Choice::new(&format!("emoji:{name}"), &format!("{g}  :{name}:"), ""))
            .collect();
        let caret = self.page.caret(p);
        self.popup(
            choices,
            (
                self.view.x + caret.x - self.scroll_x,
                self.view.y + caret.bottom() - self.scroll + 3.,
            ),
        );
    }
}

impl Editor {
    pub(super) fn language_matches(&mut self) {
        static NAMES: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
        let all = NAMES.get_or_init(|| {
            serde_json::from_value(mac::call("languages", json!({}))).unwrap_or_default()
        });
        let filter = self.fields[LANGUAGE].value().trim().to_lowercase();
        self.language_suggestions = all
            .iter()
            .filter(|name| name.contains(&filter))
            .cloned()
            .collect();
        self.language_suggestions
            .sort_by_key(|name| (!name.starts_with(&filter), name.len()));
        self.language_index = None
    }
    pub(super) fn finish_language(
        &mut self,
        chosen: Option<usize>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let new = chosen
            .and_then(|i| self.language_suggestions.get(i).cloned())
            .unwrap_or_else(|| self.fields[LANGUAGE].value());
        self.field = None;
        self.language_index = None;
        self.language_suggestions.clear();
        let Some((r, lang)) = self.code_language() else {
            return;
        };
        let new = new.trim();
        if self.doc.readonly || new == lang || new.contains(['`', '\n', '\r']) {
            return;
        }
        let original = self.doc.sel;
        let translate = |p: usize| {
            if p >= r.end {
                p.saturating_add_signed(new.len() as isize - r.len() as isize)
            } else if p > r.start {
                r.start + new.len()
            } else {
                p
            }
        };
        let mapped = Selection {
            anchor: translate(original.anchor),
            head: translate(original.head),
        };
        self.doc.replace(r, new);
        self.doc.select(mapped);
        self.remember_language(new, w, cx);
        self.changed(true, w, cx)
    }
}
