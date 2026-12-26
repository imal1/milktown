use super::{Sources, Table};
use crate::document::Document;

pub(super) fn escape(value: &str) -> String {
    let mut out = String::new();
    let mut escaped = false;
    for ch in value.chars() {
        if ch == '|' && !escaped {
            out.push('\\');
        }
        escaped = ch == '\\' && !escaped;
        if ch == '\n' {
            out.push_str("<br>")
        } else {
            out.push(ch)
        }
    }
    // An odd final slash would consume a delimiter in an unpadded cell.
    if escaped {
        out.push('\\')
    }
    out
}

// Spreadsheet clipboard data quotes cells containing line breaks, tabs or quotes.
fn spreadsheet(text: &str) -> Option<Vec<Vec<String>>> {
    let mut text = text.chars().peekable();
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut value = String::new();
    let mut quoted = false;
    let mut separator = false;
    while let Some(ch) = text.next() {
        match ch {
            '"' if quoted && text.peek() == Some(&'"') => {
                text.next();
                value.push('"')
            }
            '"' if quoted => quoted = false,
            '"' if value.is_empty() => quoted = true,
            '\t' | '\n' if !quoted => {
                if ch == '\t' {
                    separator = true;
                }
                row.push(escape(&value));
                value.clear();
                if ch == '\n' {
                    rows.push(std::mem::take(&mut row));
                }
                if row.len() > 100 || rows.len() > 1000 {
                    return None;
                }
            }
            _ => value.push(ch),
        }
    }
    if quoted || !separator {
        return None;
    }
    if !value.is_empty() || !row.is_empty() {
        row.push(escape(&value));
        rows.push(row);
    }
    Some(rows)
}

impl Table {
    pub fn paste(doc: &mut Document, text: &str) -> bool {
        if text.is_empty() || doc.readonly || !text.contains(['\t', '\r', '\n', '|']) {
            return false;
        }
        let Some(mut t) = Self::current(doc) else {
            return false;
        };
        if Self::replace_cells(doc, text) {
            return true;
        }
        let current = doc.current();
        if doc.sel.range().start < current.start || doc.sel.range().end > current.end {
            return false;
        }
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        if let Some(data) = spreadsheet(&text) {
            let (row, col) = t.at;
            let h = row + data.len();
            let w = col + data.iter().map(Vec::len).max().unwrap_or_default();
            if h <= 1000 && w <= 100 && !data.is_empty() {
                let mut sources = Sources::new(&t);
                t.rows.resize_with(h.max(t.rows.len()), Vec::new);
                t.delim.resize(w.max(t.delim.len()), "---".into());
                t.rows[0].resize(t.delim.len(), String::new());
                for v in &mut t.rows[row..h] {
                    v.resize(w.max(v.len()), String::new())
                }
                sources.resize(t.rows.len(), t.delim.len());
                for (r, values) in data.into_iter().enumerate() {
                    for (c, value) in values.into_iter().enumerate() {
                        t.rows[row + r][col + c] = value;
                    }
                }
                let out = sources.render(&t, doc);
                doc.replace(t.range, &out);
                Self::jump(doc, t.lines.start, h - 1, w - 1, false);
                return true;
            }
        }
        doc.insert(&escape(&text));
        true
    }
}
