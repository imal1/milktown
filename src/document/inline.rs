//! Markdown inline operations use the parsed delimiter spans. A single star
//! belonging to **strong** cannot by itself be an emphasis toggle.
use super::{Document, Range, Selection};
use crate::markdown::{self, COMMENT, INLINE_CODE, Kind};

struct Part {
    source: Range<usize>,
    existing: Option<(Range<usize>, Range<usize>)>,
}

fn marked(text: &str, left: &str, right: &str, flag: u32) -> (String, Range<usize>) {
    let mut left = left.to_owned();
    let mut right = right.to_owned();
    if flag == INLINE_CODE && text.contains('`') {
        let width = text.split(|ch| ch != '`').map(str::len).max().unwrap_or(0) + 1;
        left = "`".repeat(width);
        right = left.clone();
        if text.starts_with('`') || text.ends_with('`') {
            left.push(' ');
            right.insert(0, ' ');
        }
    }
    let range = left.len()..left.len() + text.len();
    (format!("{left}{text}{right}"), range)
}

fn keep_style(text: &str, left: &str, right: &str) -> String {
    if text.trim().is_empty() {
        return text.to_owned();
    }
    let start = text.len() - text.trim_start().len();
    let end = text.trim_end().len();
    format!(
        "{}{left}{}{right}{}",
        &text[..start],
        &text[start..end],
        &text[end..]
    )
}

impl Document {
    fn enclosing(&self, range: &Range<usize>, flag: u32) -> Option<(Range<usize>, Range<usize>)> {
        let row = &self.index.lines[self.line(range.start)];
        let (outer, mut inner) = row
            .marks
            .iter()
            .filter(|m| m.flags & flag != 0)
            .map(|m| m.ranges(row))
            .filter(|(r, _)| r.start <= range.start && range.end <= r.end)
            .min_by_key(|(r, _)| r.len())?;
        if flag == COMMENT
            && inner.len() >= 2
            && self.slice(inner.start..inner.start + 1) == " "
            && self.slice(inner.end - 1..inner.end) == " "
        {
            inner.start += 1;
            inner.end -= 1;
        }
        Some((outer, inner))
    }
    fn format_parts(&self, selection: &Range<usize>, flag: u32) -> Vec<Part> {
        let mut result = Vec::new();
        let mut add = |range: Range<usize>| {
            let start = range.start.max(selection.start);
            let end = range.end.min(selection.end);
            if start >= end {
                return;
            }
            let text = self.slice(start..end);
            if text.trim().is_empty() {
                return;
            }
            let range = start + text.len() - text.trim_start().len()..start + text.trim_end().len();
            result.push(Part {
                existing: self.enclosing(&range, flag),
                source: range,
            });
        };
        let mut i = self.line(selection.start);
        let last = self.line(selection.end);
        while i <= last {
            let row = &self.index.lines[i];
            match row.kind {
                Kind::Plain => {
                    let start = row.start;
                    while i < last && self.index.lines[i + 1].kind == Kind::Plain {
                        i += 1
                    }
                    add(start..self.index.lines[i].end())
                }
                Kind::Table => {
                    for cell in markdown::cells(&row.raw) {
                        add(row.start + cell.start..row.start + cell.end)
                    }
                }
                Kind::Heading(_) | Kind::Quote | Kind::Alert(_) | Kind::Item => {
                    add(row.start + row.prefix..row.end())
                }
                _ => (),
            }
            i += 1;
        }
        result
    }

    pub fn toggle_inline(&mut self, flag: u32, left: &str, right: &str) {
        if self.readonly {
            return;
        }
        let selected = self.sel.range();
        let reversed = self.sel.head < self.sel.anchor;
        let restore = |doc: &mut Document, r: Range<usize>| {
            doc.select(if reversed {
                Selection {
                    anchor: r.end,
                    head: r.start,
                }
            } else {
                Selection::from(r)
            });
        };
        if let Some((outer, inner)) = self.enclosing(&selected, flag) {
            let mut piece = self.slice(inner.clone());
            let mut start = outer.start;
            let mut end = start + piece.len();
            if selected.is_empty() {
                start += selected.start.saturating_sub(inner.start).min(piece.len());
                end = start;
            } else if selected.start >= inner.start
                && selected.end <= inner.end
                && selected != inner
                && self.line(inner.start) == self.line(inner.end)
                && self.index.lines[self.line(inner.start)]
                    .marks
                    .iter()
                    .all(|m| {
                        let r = m.ranges(&self.index.lines[self.line(inner.start)]).0;
                        r == outer || r.end <= inner.start || r.start >= inner.end
                    })
            {
                let a = self.slice(outer.start..inner.start);
                let b = self.slice(inner.end..outer.end);
                let before = keep_style(&self.slice(inner.start..selected.start), &a, &b);
                let after = keep_style(&self.slice(selected.end..inner.end), &a, &b);
                start += before.len();
                end = start + selected.len();
                piece = format!("{before}{}{after}", self.selected());
            }
            self.replace(outer, &piece);
            restore(self, start..end);
            return;
        }
        if selected.is_empty() {
            self.surround(left, right);
            return;
        }
        let parts = self.format_parts(&selected, flag);
        if parts.is_empty() {
            return;
        }
        let remove = parts.iter().all(|p| p.existing.is_some());
        let mut text = String::new();
        let mut first = None;
        let mut selected_start = 0;
        let mut selected_end = 0;
        let mut last = 0;
        for part in parts {
            let (range, value, content) = match part.existing {
                Some((outer, inner)) if remove => {
                    (outer, self.slice(inner.clone()), 0..inner.len())
                }
                Some((outer, inner)) => {
                    let content = inner.start - outer.start..inner.end - outer.start;
                    (outer.clone(), self.slice(outer), content)
                }
                None => {
                    let (value, content) =
                        marked(&self.slice(part.source.clone()), left, right, flag);
                    (part.source, value, content)
                }
            };
            if range.start < last {
                return;
            }
            let base = if let Some(base) = first {
                text.push_str(&self.slice(last..range.start));
                base
            } else {
                first = Some(range.start);
                selected_start = range.start + content.start;
                range.start
            };
            selected_end = base + text.len() + content.end;
            text.push_str(&value);
            last = range.end;
        }
        if let Some(start) = first {
            self.replace(start..last, &text);
            restore(self, selected_start..selected_end);
        }
    }
}
