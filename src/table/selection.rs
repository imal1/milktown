use super::Table;
use crate::{
    document::Document,
    markdown::{Kind, cell_bounds},
};
use std::ops::Range;

impl Table {
    /// Clamp to editable content. Leading pipes, alignment rules and padding
    /// are part of the document, but have no independent caret in rich mode.
    pub(crate) fn cell(doc: &Document, p: usize) -> Option<Range<usize>> {
        let mut n = doc.line(p);
        let lines = &doc.index.lines;
        if lines[n].kind == Kind::Delimiter {
            n = if lines.get(n + 1).is_some_and(|l| l.kind == Kind::Table) {
                n + 1
            } else {
                n - 1
            };
        }
        let line = &lines[n];
        if line.kind != Kind::Table {
            return None;
        }
        if doc.missing_cell.is_some() && line.end() == p {
            return Some(p..p);
        }
        line.cell_ranges
            .iter()
            .map(|r| line.start + r.start..line.start + r.end)
            .min_by_key(|r| p.abs_diff(p.clamp(r.start, r.end)))
    }

    /// Visiting a missing trailing column in a GFM row is selection only.
    /// Add its Markdown syntax together with the first edit, in one undo.
    pub(crate) fn fill_missing(doc: &Document, value: &str) -> Option<(String, usize)> {
        let col = doc.missing_cell?;
        let line = &doc.index.lines[doc.line(doc.cursor())];
        if line.kind != Kind::Table || doc.cursor() != line.end() || value.is_empty() {
            return None;
        }
        let bounds = cell_bounds(&line.raw);
        let pad = col.checked_sub(bounds.len())?;
        let mut out = String::new();
        if !line.raw[bounds.last()?.end..].starts_with('|') {
            out.push('|')
        }
        out.push_str(&"   |".repeat(pad));
        out.push(' ');
        out.push_str(value);
        let caret = line.end() + out.len();
        out.push_str(" |");
        Some((out, caret))
    }

    /// Replace text across multiple cells without removing separators or
    /// the header delimiter. An explicit selection of a whole table remains
    /// a structural edit, so Select All and cut/paste keep their usual meaning.
    pub(crate) fn replace_cells(doc: &mut Document, value: &str) -> bool {
        Self::replace_range(doc, doc.sel.range(), value)
    }

    pub(crate) fn replace_range(doc: &mut Document, selection: Range<usize>, value: &str) -> bool {
        Self::edit_cells(doc, selection, value, |doc, r, s, caret| {
            doc.replace(r, s);
            doc.to(caret, false);
        })
    }

    pub(crate) fn compose_cells(
        doc: &mut Document,
        selection: Range<usize>,
        value: &str,
        selected: Option<Range<usize>>,
    ) -> bool {
        Self::edit_cells(doc, selection, value, |doc, r, s, caret| {
            let marked_len = caret - r.start;
            doc.compose_with_suffix(r, s, marked_len, selected);
        })
    }

    fn edit_cells(
        doc: &mut Document,
        selection: Range<usize>,
        value: &str,
        edit: impl FnOnce(&mut Document, Range<usize>, &str, usize),
    ) -> bool {
        if selection.is_empty() || doc.readonly {
            return false;
        }
        let start = doc.line(selection.start);
        let end = doc.line(selection.end);
        let lines = &doc.index.lines;
        if lines[start].kind != Kind::Table || lines[end].kind != Kind::Table {
            return false;
        }
        let group = doc.index.group(start);
        if !group.contains(&end)
            || (selection.start == lines[group.start].start
                && selection.end == lines[group.end - 1].end())
        {
            return false;
        }
        let mut from = None;
        let mut to = 0;
        let mut rewritten = String::new();
        let mut caret = 0;
        for line in &lines[start..=end] {
            if line.kind == Kind::Delimiter {
                continue;
            }
            for r in &line.cell_ranges {
                let a = selection.start.max(r.start + line.start);
                let b = selection.end.min(r.end + line.start);
                if a > b {
                    continue;
                }
                if selection.start == a && b == selection.end {
                    return false;
                }
                if from.is_none() {
                    from = Some(a);
                    rewritten = super::clipboard::escape(value);
                    caret = a + rewritten.len();
                } else {
                    rewritten.push_str(&doc.slice(to..a));
                }
                to = b;
            }
        }
        if let Some(a) = from {
            edit(doc, a..to, &rewritten, caret);
        }
        true
    }
}

impl Table {
    pub(crate) fn move_missing(doc: &mut Document, right: bool, width: usize) -> bool {
        let n = doc.line(doc.cursor());
        let l = &doc.index.lines[n];
        if l.kind != Kind::Table {
            return false;
        }
        let spans = &l.cell_ranges;
        if spans.len() >= width {
            return false;
        }
        let Some(last) = spans.last() else {
            return false;
        };
        let end = l.start + last.end;
        if let Some(col) = doc.missing_cell {
            if !right && col == spans.len() {
                doc.to(end, false)
            } else if right && col + 1 >= width {
                doc.to(end, false);
                let next = Self::edge(doc, true).unwrap_or(end);
                if next != end {
                    doc.to(next, false);
                } else {
                    doc.to(doc.line_bounds(n).end, false);
                    doc.missing_cell = Some(col);
                }
            } else {
                doc.missing_cell = Some(if right {
                    col + 1
                } else {
                    col.saturating_sub(1)
                })
            }
            return true;
        }
        if right && doc.cursor() == end {
            let col = spans.len();
            doc.to(l.end(), false);
            doc.missing_cell = Some(col);
            return true;
        }
        false
    }
}
