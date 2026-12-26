use super::*;
use crate::markdown::MATH;

impl Editor {
    pub(super) fn fence_text(&self) -> Option<Range<usize>> {
        let d = &self.doc;
        let group = d.index.group(d.line(d.cursor()));
        let top = &d.index.lines[group.start];
        if !matches!(top.kind, Kind::FenceStart(_) | Kind::MathStart) {
            return None;
        }
        let end = group.end
            - usize::from(matches!(
                d.index.lines[group.end - 1].kind,
                Kind::MathEnd | Kind::FenceEnd
            ));
        if end <= group.start + 1 {
            return Some(top.end()..top.end());
        }
        Some(d.index.lines[group.start + 1].start..d.index.lines[end - 1].end())
    }
    pub(super) fn formula(&self) -> Option<(Range<usize>, Range<usize>, bool)> {
        let d = &self.doc;
        let i = d.line(d.cursor());
        let line = &d.index.lines[i];
        if line.kind == Kind::MathSingle {
            let raw = line.raw.trim();
            let start = line.start + line.raw.len() - line.raw.trim_start().len();
            let end = start + raw.len();
            return Some((start..end, start + 2..end - 2, true));
        }
        let top = &d.index.lines[d.index.group(i).start];
        if top.kind == Kind::MathStart
            || self.prefs.on("codeMath")
                && matches!(&top.kind,Kind::FenceStart(v) if matches!(v.as_str(),"math"|"latex-math"))
        {
            return Some((self.group_bounds(), self.fence_text()?, true));
        }
        if !self.prefs.on("math") {
            return None;
        }
        let local = d.cursor() - line.start;
        let mark = line.marks.iter().find(|m| {
            m.flags & MATH != 0
                && (m.flags & markdown::math::LEGACY == 0 || self.prefs.on("legacyMath"))
                && m.outer.start <= local
                && local <= m.outer.end
        })?;
        let (outer, inner) = mark.ranges(line);
        Some((outer, inner, false))
    }
    pub(super) fn current_figure(&self) -> Option<(&'static str, Range<usize>, &str)> {
        if let Some((_, inside, display)) = self.formula() {
            return Some((if display { "math" } else { "inline" }, inside, "math"));
        }
        let doc = &self.doc;
        let group = doc.index.group(doc.line(doc.cursor()));
        let Kind::FenceStart(language) = &doc.index.lines[group.start].kind else {
            return None;
        };
        let kind = match language.as_str() {
            "sequence" | "sequence-diagram" => "sequence",
            "mermaid" | "zenuml" => "mermaid",
            "flow" | "flowchart" => "flow",
            _ => return None,
        };
        Some((kind, self.fence_text()?, language))
    }
    fn rendered_formula(&self, source: &str, at: usize, display: bool) -> String {
        let lines = &self.doc.index;
        let eqs = markdown::math::Equations::collect(
            lines,
            self.prefs.get("mathNumber"),
            self.prefs.on("mathLines"),
        );
        let n = lines.line_at(at);
        if display {
            eqs.block(lines.group(n).start, source).into_owned()
        } else {
            eqs.inline(n, source).into_owned()
        }
    }
    pub fn save_figure(&mut self, format: &str, path: &Path, w: &Window) {
        let Some((kind, range, language)) = self.current_figure() else {
            return;
        };
        if self.file.path.as_ref() == Some(&storage::canonical(path)) {
            self.notify(self.tr("Choose a different output file", "请选择其他文件作为输出"));
            return;
        }
        let text = self.doc.slice(range.clone());
        let data = if matches!(kind, "math" | "inline") {
            self.rendered_formula(&text, range.start, kind == "math")
                .into()
        } else {
            markdown::diagram_source(language, &text)
        };
        let mut args = crate::export::figure_request(&data, kind, &self.theme, path, format);
        args["physics"] = self.prefs.on("physics").into();
        self.spawn_job(w, "saved-figure", "figure", args)
    }
    pub(super) fn math_action(&mut self, id: &str, w: &mut Window, cx: &mut Context<Self>) {
        let Some((outer, inner, display)) = self.formula() else {
            return;
        };
        let tex = self.doc.slice(inner);
        match id {
            "math-copy" => mac::clipboard(&self.doc.slice(outer), None),
            "copy-tex" => mac::clipboard(&tex, None),
            "copy-mathml" => self.spawn_job(
                w,
                "mathml",
                "render",
                json!({"kind":"mathml","physics":self.prefs.on("physics"),"source":self.rendered_formula(&tex,outer.start,display),"display":display,"width":720,"size":16}),
            ),
            "math-image" => {
                let rendered = self.rendered_formula(&tex, outer.start, display);
                let selection = if display {
                    format!("$$\n{rendered}\n$$")
                } else {
                    format!("${rendered}$")
                };
                let args = crate::export::make_request(
                    &selection,
                    &self.prefs,
                    &self.theme,
                    self.file.path.as_deref(),
                    None,
                    "copy-image",
                    &self.title(),
                );
                self.spawn_job(w, "copy-render", "export", args)
            }
            "delete-math" if !self.doc.readonly => {
                self.doc.replace(outer, "");
                self.changed(true, w, cx)
            }
            _ => (),
        }
    }
    pub(super) fn remember_language(&mut self, lang: &str, w: &mut Window, cx: &mut Context<Self>) {
        if !lang.is_empty()
            && lang.len() <= 96
            && !lang.contains(['`', '~', '\n', '\r'])
            && self.prefs.get("lastCodeLang") != lang
        {
            self.prefs.set("lastCodeLang", lang);
            self.apply_prefs(w, cx);
        }
    }
    pub(super) fn fence_return(&mut self, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let caret = self.doc.cursor();
        let line = &self.doc.index.lines[self.doc.line(caret)];
        let Kind::FenceStart(language) = &line.kind else {
            return false;
        };
        if !self.doc.sel.empty() || self.doc.readonly || caret != line.end() {
            return false;
        }
        let previous = language.clone();
        let extra = self.prefs.code_language(true);
        let apply = previous.is_empty() && !extra.is_empty();
        self.doc.enter(false, false, self.prefs.on("autoIndent"));
        if apply {
            let next = self.doc.cursor() + extra.len();
            // One separate transaction lets either Backspace or Undo remove
            // the suggested language without removing the new fence.
            self.doc.replace(caret..caret, extra);
            self.doc.to(next, false);
            self.automatic_language = Some((self.doc.index.generation, next))
        } else {
            self.remember_language(&previous, w, cx)
        }
        true
    }
    pub(super) fn code_return(&mut self) -> bool {
        if !self.prefs.on("autoIndent") || !self.doc.sel.empty() || self.doc.readonly {
            return false;
        }
        let caret = self.doc.cursor();
        let l = &self.doc.index.lines[self.doc.line(caret)];
        let Kind::Code(lang) = &l.kind else {
            return false;
        };
        let Some((before, after)) = l.raw.split_at_checked(caret - l.start) else {
            return false;
        };
        let code = before.trim_end();
        let ending = match code.chars().last() {
            Some('{') => "}",
            Some('[') => "]",
            Some('(') => ")",
            Some(':') if matches!(lang.as_str(), "py" | "python" | "yaml" | "yml") => "",
            _ => return false,
        };
        // Do not create a new indentation level for a comment or a quoted delimiter.
        let mut quote = None;
        let mut escaped = false;
        for (i, ch) in code.char_indices() {
            if escaped {
                escaped = false;
                continue;
            }
            if ch == '\\' {
                escaped = true;
                continue;
            }
            if let Some(q) = quote {
                if q == ch {
                    quote = None
                }
                continue;
            }
            if matches!(ch, '\'' | '"' | '`') {
                quote = Some(ch)
            }
            if code[i..].starts_with("//")
                || ch == '#' && matches!(lang.as_str(), "py" | "python" | "yaml" | "yml")
            {
                return false;
            }
        }
        if quote.is_some() {
            return false;
        }
        let size = self.prefs.code_indent();
        let unit = if size == 0 {
            "\t".to_owned()
        } else {
            " ".repeat(size)
        };
        let prefix = &before[..before.len() - before.trim_start().len()];
        let eol = self.doc.eol;
        let mut text = format!("{eol}{prefix}{unit}");
        let offset = caret + text.len();
        if !ending.is_empty() && after.starts_with(ending) {
            text.push_str(eol);
            text.push_str(prefix)
        }
        self.doc.insert(&text);
        self.doc.to(offset, false);
        true
    }
    pub(super) fn code_action(&mut self, id: &str, w: &mut Window, cx: &mut Context<Self>) {
        if self.doc.readonly || self.field.is_some() {
            return;
        }
        let Some((_, language)) = self.code_language() else {
            return;
        };
        let Some(body) = self.fence_text() else {
            return;
        };
        let rev = self.doc.revision;
        if id == "delete-code" {
            self.doc.replace(self.group_bounds(), "");
        } else {
            let span = if id == "indent-selection" {
                let lines = self.doc.selected_lines();
                let range = lines.start.max(body.start)..lines.end.min(body.end);
                if range.is_empty() {
                    return;
                }
                range
            } else {
                body.clone()
            };
            let size = self.prefs.code_indent();
            let unit = if size == 0 {
                "\t".to_owned()
            } else {
                " ".repeat(size)
            };
            let source = self.doc.slice(body.clone());
            let replaced = reindent(
                &source,
                &language,
                &unit,
                span.start - body.start..span.end - body.start,
            );
            let start = span.start;
            let replacement =
                &replaced[span.start - body.start..replaced.len() - (body.end - span.end)];
            self.doc.replace(span, replacement);
            self.doc.select(start..start + replacement.len());
        }
        self.changed(self.doc.revision != rev, w, cx)
    }
}

// Keep the user's code and line endings intact. Adjust leading whitespace
// only, and ignore delimiters inside quoted strings or comments.
fn reindent(source: &str, language: &str, unit: &str, selection: Range<usize>) -> String {
    let mut depth: usize = 0;
    let mut offset = 0;
    let mut out = String::with_capacity(source.len());
    let mut block = false;
    let significant = matches!(
        language,
        "python" | "py" | "yaml" | "yml" | "haskell" | "makefile"
    );
    for raw in source.split_inclusive('\n') {
        let line = raw.trim_start_matches([' ', '\t']);
        let lead = raw.len() - line.len();
        let indent = if significant {
            let count = raw[..lead]
                .chars()
                .map(|c| if c == '\t' { 4 } else { 1 })
                .sum::<usize>();
            if unit == "\t" {
                "\t".repeat(count / 4) + &" ".repeat(count % 4)
            } else {
                " ".repeat(count)
            }
        } else {
            let closers = line
                .chars()
                .take_while(|c| matches!(c, ')' | ']' | '}'))
                .count();
            unit.repeat(depth.saturating_sub(closers).min(128))
        };
        if selection.contains(&offset) && !line.trim().is_empty() && !block {
            out.push_str(&indent);
            out.push_str(line)
        } else {
            out.push_str(raw)
        }
        offset += raw.len();
        let mut quote = None;
        let mut it = line.chars().peekable();
        while let Some(ch) = it.next() {
            if block {
                if ch == '*' && it.peek() == Some(&'/') {
                    it.next();
                    block = false
                }
            } else if let Some(end) = quote {
                if ch == '\\' {
                    it.next();
                } else if ch == end {
                    quote = None
                }
            } else if ch == '/' && it.peek() == Some(&'/') {
                break;
            } else if ch == '/' && it.peek() == Some(&'*') {
                it.next();
                block = true
            } else if matches!(ch, '"' | '\'' | '`') {
                quote = Some(ch)
            } else if matches!(ch, '[' | '{' | '(') {
                depth += 1
            } else if matches!(ch, ']' | '}' | ')') {
                depth = depth.saturating_sub(1)
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::reindent;
    #[test]
    fn indent_preserves_quotes_comments_and_crlf() {
        let raw = "fn example() {\r\nprint(\"}\"); // }\r\n/* { */\r\n}\r\n";
        assert_eq!(
            reindent(raw, "rust", "  ", 0..raw.len()),
            "fn example() {\r\n  print(\"}\"); // }\r\n  /* { */\r\n}\r\n"
        );
    }
}
