//! Retain the whitespace in each existing source cell. A table command uses
//! the original row and column coordinates even when two values are identical.
use super::Table;
use crate::{
    document::Document,
    markdown::{cell_bounds, cells},
};

pub(super) struct Sources {
    pub rows: Vec<Option<usize>>,
    pub columns: Vec<Option<usize>>,
}

impl Sources {
    pub fn new(t: &Table) -> Self {
        Self {
            rows: (0..t.rows.len())
                .map(|row| Some(t.lines.start + row + usize::from(row != 0)))
                .collect(),
            columns: (0..t.delim.len()).map(Some).collect(),
        }
    }

    pub fn resize(&mut self, rows: usize, cols: usize) {
        self.rows.resize(rows, None);
        self.columns.resize(cols, None);
    }

    pub fn render(&self, t: &Table, doc: &Document) -> String {
        let mut output = String::new();
        let delimiter = Some(t.lines.start + 1);
        let origins = self.rows[..1]
            .iter()
            .chain([&delimiter])
            .chain(&self.rows[1..]);
        let rows = t.rows[..1].iter().chain([&t.delim]).chain(&t.rows[1..]);
        for (idx, (origin, values)) in origins.zip(rows).enumerate() {
            let original = origin.and_then(|i| doc.index.lines.get(i));
            if let Some(line) = original {
                self.write_line(&mut output, &line.raw, values, idx <= 1);
            } else {
                output.push('|');
                for v in values {
                    output.push(' ');
                    output.push_str(v);
                    output.push_str(" |")
                }
            }
            if idx != t.rows.len() {
                if let Some(l) = original
                    && l.eol > 0
                {
                    output.push_str(&doc.slice(l.end()..l.end() + l.eol));
                } else {
                    output.push_str(doc.eol)
                }
            }
        }
        output
    }

    fn write_line(&self, output: &mut String, raw: &str, values: &[String], full_width: bool) {
        let bounds = cell_bounds(raw);
        let inner = cells(raw);
        let Some(first) = bounds.first() else { return };
        let last = bounds.last().unwrap();
        let prefix = &raw[..first.start];
        let suffix = &raw[last.end..];
        let unchanged = self.columns.iter().enumerate().all(|(i, v)| *v == Some(i));
        if unchanged
            && (!full_width || inner.len() == values.len())
            && inner.len() <= values.len()
            && inner.iter().zip(values).all(|(r, v)| raw[r.clone()] == *v)
            && values[inner.len()..].iter().all(|v| v.is_empty())
        {
            output.push_str(raw);
            return;
        }
        output.push_str(prefix);
        // A missing border pipe is optional unless it would lose an empty cell.
        if !prefix.contains('|') && (values.len() == 1 || values[0].is_empty()) {
            output.push('|')
        }
        for (col, value) in self.columns.iter().zip(values).enumerate() {
            if col > 0 {
                output.push('|')
            }
            let (origin, content) = value;
            if let Some(old) = *origin
                && let Some(range) = bounds.get(old)
            {
                output.push_str(&raw[range.start..inner[old].start]);
                output.push_str(content);
                output.push_str(&raw[inner[old].end..range.end]);
            } else {
                output.push(' ');
                output.push_str(content);
                output.push(' ');
            }
        }
        if !suffix.contains('|')
            && (values.len() == 1 || values.last().is_some_and(String::is_empty))
        {
            output.push('|')
        }
        output.push_str(suffix);
    }
}
