use super::{Document, Range, Selection};
use crate::markdown::Kind;

impl Document {
    /// Apply an ordered list of Markdown marker edits as a single undo step.
    /// Selection endpoints track the original content in either direction.
    pub(super) fn markers(&mut self, edits: Vec<(Range<usize>, String)>) {
        let Some((first, _)) = edits.first() else {
            return;
        };
        let start = first.start;
        let mut last = start;
        let mut output = String::new();
        let mut selection = self.sel;
        for (r, text) in edits {
            output.push_str(&self.slice(last..r.start));
            let left = start + output.len();
            let right = left + r.len();
            for end in [&mut selection.anchor, &mut selection.head] {
                if *end >= right {
                    *end = *end - r.len() + text.len();
                } else if *end >= left {
                    *end = left + text.len();
                }
            }
            output.push_str(&text);
            last = r.end;
        }
        self.replace(start..last, &output);
        self.select(selection);
    }

    /// Retain the author's syntax where it supports the selected level.
    /// A Setext underline and the heading above it form a single paragraph.
    pub fn heading(&mut self, level: impl Fn(u8) -> u8) {
        self.heading_syntax(level, false)
    }
    pub fn heading_syntax(&mut self, level: impl Fn(u8) -> u8, setext: bool) {
        if self.readonly {
            return;
        }
        let range = self.selected_lines();
        let lines = &self.index.lines;
        let mut first = self.line(range.start);
        if matches!(lines[first].kind, Kind::Setext) {
            first = first.saturating_sub(1);
        }
        let last = self.line(range.end);
        let mut edits = Vec::new();
        let mut suffix = [0, 0];
        for i in first..=last {
            let l = &lines[i];
            let old = match l.kind {
                Kind::Heading(h) => h,
                Kind::Plain | Kind::Empty if first == last || !l.raw.trim().is_empty() => 0,
                Kind::Item | Kind::Quote | Kind::Alert(_) if first == last || level(0) == 0 => 0,
                _ => continue,
            };
            let new = level(old).min(6);
            if new == old {
                if new == 0
                    && matches!(l.kind, Kind::Item | Kind::Quote | Kind::Alert(_))
                    && l.prefix > 0
                {
                    let indent = l.raw.len() - l.raw.trim_start().len();
                    edits.push((l.start + indent..l.start + l.prefix, String::new()));
                }
                continue;
            }
            let indent = l.raw.len() - l.raw.trim_start().len();
            let start = l.start + indent;
            if old > 0
                && l.prefix == 0
                && let Some(rule) = lines.get(i + 1).filter(|r| r.kind == Kind::Setext)
            {
                if matches!(new, 1 | 2) {
                    let len = rule.raw.trim().len();
                    let p = rule.start + rule.raw.len() - rule.raw.trim_start().len();
                    let mark = if new == 1 { "=" } else { "-" };
                    edits.push((p..p + len, mark.repeat(len)));
                } else {
                    if new > 0 {
                        edits.push((start..start, format!("{} ", "#".repeat(new as usize))))
                    }
                    edits.push((l.end()..rule.end(), String::new()));
                }
                continue;
            }
            let marker_end = if l.prefix > 0 {
                l.start + l.prefix
            } else {
                start
            };
            let underline = setext && matches!(new, 1 | 2) && !l.content().trim().is_empty();
            let replacement = if new == 0 || underline {
                String::new()
            } else {
                let symbol = if old > 0 && l.raw[indent..].starts_with('＃') {
                    "＃"
                } else {
                    "#"
                };
                let gap = if old > 0 && l.prefix > 0 && l.raw[..l.prefix].ends_with(['#', '＃']) {
                    ""
                } else if old > 0 && l.raw[..l.prefix].ends_with('\t') {
                    "\t"
                } else {
                    " "
                };
                format!("{}{gap}", symbol.repeat(new as usize))
            };
            edits.push((start..marker_end, replacement));
            if new == 0 || underline {
                // A closing ATX marker only counts after whitespace.
                let body = l.content().trim_end();
                let bare = body.trim_end_matches('#');
                if old > 0 && body.len() != bare.len() && bare.ends_with(char::is_whitespace) {
                    edits.push((
                        marker_end + bare.trim_end().len()..marker_end + body.len(),
                        String::new(),
                    ));
                }
            }
            if underline {
                let rule = if new == 1 { "===" } else { "---" };
                let newline = if l.eol > 0 {
                    self.slice(l.end()..l.end() + l.eol)
                } else {
                    self.eol.to_string()
                };
                let insertion = format!("{newline}{}{rule}", &l.raw[..indent]);
                for (i, p) in [self.sel.anchor, self.sel.head].into_iter().enumerate() {
                    if p == l.end() {
                        suffix[i] = insertion.len();
                    }
                }
                edits.push((l.end()..l.end(), insertion));
            }
        }
        self.markers(edits);
        if suffix != [0, 0] {
            self.select(Selection {
                anchor: self.sel.anchor.saturating_sub(suffix[0]),
                head: self.sel.head.saturating_sub(suffix[1]),
            })
        }
    }

    pub(super) fn split_setext(&mut self, n: usize, p: usize) {
        let l = &self.index.lines[n];
        let rule = &self.index.lines[n + 1];
        let mut replacement = self.slice(l.end()..rule.end());
        replacement.push_str(self.eol);
        replacement.push_str(self.eol);
        let cursor = p + replacement.len();
        replacement.push_str(&self.slice(p..l.end()));
        self.replace(p..rule.end(), &replacement);
        self.select(Selection::caret(cursor));
    }
}
