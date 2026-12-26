use crate::{
    document::Document,
    markdown::{Kind, cells},
};
use std::ops::Range;
mod clipboard;
mod selection;
mod source;
use source::Sources;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Align {
    Left,
    Right,
    Center,
}
pub fn align(s: &str) -> Align {
    if s.ends_with(':') {
        if s.starts_with(':') {
            Align::Center
        } else {
            Align::Right
        }
    } else {
        Align::Left
    }
}
#[derive(Debug, Copy, Clone, PartialEq)]
pub enum TableOp {
    Next,
    Previous,
    RowBefore,
    RowAfter,
    ColBefore,
    ColAfter,
    DeleteRow,
    DeleteCol,
    Up,
    Down,
    Left,
    Right,
    Alignment(Align),
    SelectRow,
    SelectCell,
    Prettify,
    Remove,
    Resize(usize, usize),
}
#[derive(Debug)]
pub struct Table {
    pub rows: Vec<Vec<String>>,
    pub delim: Vec<String>,
    pub range: Range<usize>,
    pub lines: Range<usize>,
    pub at: (usize, usize),
}
pub fn template(r: usize, c: usize, eol: &str) -> String {
    let blank = vec![String::new(); c.clamp(1, 100)];
    let t = Table {
        rows: vec![blank.clone(); r.clamp(1, 1000)],
        delim: vec!["---".into(); blank.len()],
        range: 0..0,
        lines: 0..0,
        at: (0, 0),
    };
    t.markdown(eol)
}
impl Table {
    /// The toolbar can target a different column from the current selection.
    /// Move both selection endpoints across the edited delimiter if necessary.
    pub fn align_column(doc: &mut Document, column: usize, align: Align) -> bool {
        if doc.readonly {
            return false;
        }
        let n = doc.line(doc.cursor());
        if !doc.index.lines[n].kind.table() {
            return false;
        }
        let row = doc.index.group(n).start + 1;
        let Some(line) = doc
            .index
            .lines
            .get(row)
            .filter(|l| l.kind == Kind::Delimiter)
        else {
            return false;
        };
        let Some(range) = line.cell_ranges.get(column).cloned() else {
            return false;
        };
        let original = &line.raw[range.clone()];
        let rule = match align {
            Align::Center => ":---:",
            Align::Left => ":---",
            Align::Right => "---:",
        };
        if rule == original {
            return false;
        }
        let span = line.start + range.start..line.start + range.end;
        let adjust = |p: usize| {
            if p >= span.end {
                p - span.len() + rule.len()
            } else {
                p.min(span.start + rule.len())
            }
        };
        let selection = crate::document::Selection {
            anchor: adjust(doc.sel.anchor),
            head: adjust(doc.sel.head),
        };
        doc.replace(span.clone(), rule);
        doc.select(selection);
        true
    }
    pub fn complete_header(doc: &mut Document) -> bool {
        if !doc.sel.empty() || doc.readonly {
            return false;
        }
        let n = doc.line(doc.cursor());
        let line = &doc.index.lines[n];
        if line.kind != Kind::Plain
            || doc.cursor() != line.end()
            || !line.raw.trim().starts_with('|')
            || !line.raw.trim_end().ends_with('|')
        {
            return false;
        }
        let spans = cells(&line.raw);
        if spans.is_empty() || spans.len() > 100 || line.raw.trim().len() <= 1 {
            return false;
        }
        let e = doc.eol;
        doc.insert(&format!(
            "{e}|{}{}|{}",
            " --- |".repeat(spans.len()),
            e,
            "     |".repeat(spans.len())
        ));
        Self::jump(doc, n, 1, 0, false);
        true
    }
    /// Derive the active cell directly from parsed row ranges. Navigation
    /// and row selection never need to allocate strings for other cells.
    fn position(doc: &Document) -> Option<(Range<usize>, usize, usize, usize)> {
        let i = doc.line(doc.cursor());
        let line = &doc.index.lines[i];
        if !line.kind.table() {
            return None;
        }
        let group = doc.index.group(i);
        if group.len() < 2 || doc.index.lines[group.start + 1].kind != Kind::Delimiter {
            return None;
        }
        let count = doc.index.lines[group.clone()]
            .iter()
            .map(|l| l.cell_ranges.len())
            .max()?
            .max(1);
        let row = (i - group.start).saturating_sub(1).min(group.len() - 2);
        let at = doc.cursor() - line.start;
        let col = doc
            .missing_cell
            .unwrap_or_else(|| {
                line.cell_ranges
                    .partition_point(|r| r.end < at)
                    .min(line.cell_ranges.len().saturating_sub(1))
            })
            .min(count - 1);
        Some((group, count, row, col))
    }

    pub fn current(doc: &Document) -> Option<Self> {
        let (group, count, i, j) = Self::position(doc)?;
        // Keep body rows ragged. A wide header followed by many short
        // lines must not create a width × height grid of String objects.
        let mut rows = Vec::with_capacity(group.len() - 1);
        let mut delim = Vec::new();
        let at = (i, j);
        for line in &doc.index.lines[group.clone()] {
            let row: Vec<String> = line
                .cell_ranges
                .iter()
                .map(|r| line.raw[r.clone()].to_owned())
                .collect();
            if line.kind == Kind::Delimiter {
                delim = row
            } else {
                rows.push(row)
            }
        }
        delim.resize(count, "---".into());
        rows[0].resize(count, String::new());
        Some(Self {
            rows,
            delim,
            range: doc.line_bounds(group.start).start..doc.line_bounds(group.end - 1).end,
            lines: group,
            at,
        })
    }
    pub fn markdown(&self, eol: &str) -> String {
        let mut widths = vec![3; self.delim.len()];
        let width = |s: &str| {
            s.chars()
                .map(|c| if c as u32 >= 0x2e80 { 2 } else { 1 })
                .sum::<usize>()
        };
        for row in self.rows.iter().chain([&self.delim]) {
            for (i, v) in row.iter().enumerate() {
                widths[i] = widths[i].max(width(v))
            }
        }
        let mut buf = Vec::new();
        for (i, row) in self.rows[..1]
            .iter()
            .chain([&self.delim])
            .chain(&self.rows[1..])
            .enumerate()
        {
            let mut s = "|".to_owned();
            for (j, v) in row.iter().enumerate() {
                s.push(' ');
                if i == 1 {
                    let (l, r) = (v.starts_with(':'), v.ends_with(':'));
                    if l {
                        s.push(':')
                    }
                    s.push_str(&"-".repeat((widths[j] - usize::from(l) - usize::from(r)).max(1)));
                    if r {
                        s.push(':')
                    }
                } else {
                    s.push_str(v);
                    s.push_str(&" ".repeat(widths[j] - width(v)));
                }
                s.push_str(" |");
            }
            buf.push(s)
        }
        buf.join(eol)
    }
    /// Hit testing yields source bytes. Keep horizontal navigation out of a table's pipes and alignment row.
    pub fn edge(doc: &Document, right: bool) -> Option<usize> {
        let n = doc.line(doc.cursor());
        let line = &doc.index.lines[n];
        if line.kind != Kind::Table {
            return None;
        }
        let at = doc.cursor() - line.start;
        let ranges = &line.cell_ranges;
        let idx = ranges
            .iter()
            .position(|r| if right { at == r.end } else { at == r.start })?;
        if right {
            if let Some(next) = ranges.get(idx + 1) {
                return Some(line.start + next.start);
            }
        } else if idx > 0 {
            return Some(line.start + ranges[idx - 1].end);
        }
        let mut next = n;
        loop {
            if right {
                next += 1
            } else if next > 0 {
                next -= 1
            } else {
                return Some(doc.cursor());
            }
            let Some(row) = doc.index.lines.get(next) else {
                return Some(doc.cursor());
            };
            if row.kind == Kind::Delimiter {
                continue;
            }
            if row.kind != Kind::Table {
                return Some(if right { row.start } else { row.end() });
            }
            let spans = &row.cell_ranges;
            return Some(
                row.start
                    + if right {
                        spans.first()?.start
                    } else {
                        spans.last()?.end
                    },
            );
        }
    }
    pub fn jump(doc: &mut Document, top: usize, row: usize, col: usize, select: bool) {
        let i = top + row + usize::from(row > 0);
        if let Some(l) = doc.index.lines.get(i) {
            let v = &l.cell_ranges;
            if let Some(r) = v.get(col) {
                let r = r.start + l.start..r.end + l.start;
                if select {
                    doc.select(r)
                } else {
                    doc.to(r.end, false)
                }
            } else if !doc.readonly
                && l.kind == Kind::Table
                && doc.index.lines[doc.index.group(i)]
                    .iter()
                    .any(|line| col < line.cell_ranges.len())
            {
                doc.to(l.end(), false);
                doc.missing_cell = Some(col)
            }
        }
    }
    pub fn reorder(doc: &mut Document, column: bool, from: usize, to: usize) -> bool {
        if doc.readonly || from == to {
            return false;
        }
        let Some(mut t) = Self::current(doc) else {
            return false;
        };
        if from.max(to) >= if column { t.delim.len() } else { t.rows.len() } {
            return false;
        }
        let (mut row, mut col) = t.at;
        let mut sources = Sources::new(&t);
        if column {
            for values in t.rows.iter_mut().chain([&mut t.delim]) {
                if from.min(to) >= values.len() {
                    continue;
                }
                let value = if from < values.len() {
                    values.remove(from)
                } else {
                    String::new()
                };
                if to > values.len() {
                    values.resize_with(to, String::new)
                }
                values.insert(to, value)
            }
            let moved = sources.columns.remove(from);
            sources.columns.insert(to, moved);
            col = to;
        } else {
            let value = t.rows.remove(from);
            t.rows.insert(to, value);
            let moved = sources.rows.remove(from);
            sources.rows.insert(to, moved);
            row = to;
        }
        t.rows[0].resize(t.delim.len(), String::new());
        let out = sources.render(&t, doc);
        doc.replace(t.range, &out);
        Self::jump(doc, t.lines.start, row, col, false);
        true
    }
    pub fn apply(doc: &mut Document, op: TableOp) -> bool {
        use TableOp::*;
        let Some((group, w, mut i, mut j)) = Self::position(doc) else {
            return false;
        };
        let top = group.start;
        let h = group.len() - 1;
        match op {
            SelectRow => {
                doc.select(doc.current());
                return true;
            }
            SelectCell => {
                Self::jump(doc, top, i, j, true);
                return true;
            }
            Next if i + 1 < h || j + 1 < w => {
                if j + 1 < w {
                    j += 1
                } else {
                    i += 1;
                    j = 0
                }
                Self::jump(doc, top, i, j, true);
                return true;
            }
            Previous => {
                if j > 0 {
                    j -= 1
                } else if i > 0 {
                    i -= 1;
                    j = w - 1;
                }
                Self::jump(doc, top, i, j, true);
                return true;
            }
            _ if doc.readonly => return true,
            Remove => {
                doc.replace(
                    doc.line_bounds(top).start..doc.line_bounds(group.end - 1).end,
                    "",
                );
                return true;
            }
            _ => (),
        }
        let Some(mut t) = Self::current(doc) else {
            return false;
        };
        let mut sources = Sources::new(&t);
        match op {
            SelectRow | SelectCell | Previous | Remove => unreachable!(),
            RowBefore | RowAfter | Next => {
                i += usize::from(op != RowBefore);
                if op == Next {
                    j = 0
                }
                t.rows.insert(i, vec![String::new(); w]);
                sources.rows.insert(i, None);
            }
            ColBefore | ColAfter => {
                j += usize::from(op == ColAfter);
                for row in &mut t.rows {
                    if row.len() >= j {
                        row.insert(j, String::new())
                    }
                }
                t.delim.insert(j, "---".into());
                sources.columns.insert(j, None);
            }
            DeleteRow => {
                if h <= 1 {
                    doc.replace(t.range, "");
                    return true;
                }
                t.rows.remove(i);
                sources.rows.remove(i);
                i = i.min(h - 2);
            }
            DeleteCol => {
                if w <= 1 {
                    doc.replace(t.range, "");
                    return true;
                }
                for r in &mut t.rows {
                    if j < r.len() {
                        r.remove(j);
                        if r.is_empty() {
                            r.push(String::new());
                        }
                    }
                }
                t.delim.remove(j);
                sources.columns.remove(j);
                j = j.min(w - 2);
            }
            Up | Down => {
                let target = if op == Up {
                    i.saturating_sub(1)
                } else {
                    (i + 1).min(h - 1)
                };
                t.rows.swap(i, target);
                sources.rows.swap(i, target);
                i = target
            }
            Left | Right => {
                let target = if op == Left {
                    j.saturating_sub(1)
                } else {
                    (j + 1).min(w - 1)
                };
                t.delim.swap(j, target);
                sources.columns.swap(j, target);
                for row in &mut t.rows {
                    if row.len() <= j.min(target) {
                        continue;
                    }
                    if row.len() <= j.max(target) {
                        row.resize_with(j.max(target) + 1, String::new)
                    }
                    row.swap(j, target)
                }
                j = target
            }
            Alignment(a) => {
                t.delim[j] = match a {
                    Align::Left => ":---",
                    Align::Right => "---:",
                    Align::Center => ":---:",
                }
                .into()
            }
            Prettify => (),
            Resize(r, c) => {
                let (r, c) = (r.clamp(1, 1000), c.clamp(1, 100));
                t.rows.resize_with(r, Vec::new);
                sources.resize(r, c);
                for row in &mut t.rows {
                    row.resize(c, String::new())
                }
                t.delim.resize(c, "---".into());
                i = i.min(r - 1);
                j = j.min(c - 1);
            }
        }
        t.rows[0].resize(t.delim.len(), String::new());
        let s = if op == Prettify {
            t.markdown(doc.eol)
        } else {
            sources.render(&t, doc)
        };
        if s != doc.slice(t.range.clone()) {
            doc.replace(t.range, &s);
        }
        Self::jump(doc, top, i, j, false);
        true
    }
}
