//! Marker-level edits for list and quote commands. The list prefix can
//! contain a quote, indentation, a bullet/number, and a task checkbox.
use super::Document;
use crate::markdown::{Kind, Line, Prefix};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ListStyle {
    Bullet,
    Ordered,
    Task,
    Quote,
}

impl ListStyle {
    pub fn matches(self, line: &Line) -> bool {
        if self == Self::Quote {
            return matches!(line.kind, Kind::Quote | Kind::Alert(_));
        }
        line.list().is_some_and(|p| {
            p.marker.is_some()
                && match self {
                    Self::Task => p.task.is_some(),
                    Self::Ordered => p.number.is_some(),
                    Self::Bullet => p.number.is_none() && p.task.is_none(),
                    Self::Quote => false,
                }
        })
    }
}

/// Exclude whitespace that belongs to the nesting syntax of a quote.
fn quote_end(line: &Line) -> usize {
    if !matches!(line.kind, Kind::Quote | Kind::Alert(_)) {
        return 0;
    }
    let prefix = &line.raw[..line.prefix];
    let Some((i, ch)) = prefix
        .char_indices()
        .rev()
        .find(|(_, c)| matches!(c, '>' | '＞' | '》' | '〉'))
    else {
        return 0;
    };
    let end = i + ch.len_utf8();
    end + usize::from(prefix[end..].starts_with([' ', '\t']))
}

impl Document {
    /// Toggle only if every selected item already uses the requested style.
    /// A checked item retains its checkbox when changing list numbering.
    pub fn list_style(&mut self, style: ListStyle, bullet: &str) {
        self.list_syntax(style, bullet, false)
    }
    pub fn list_syntax(&mut self, style: ListStyle, bullet: &str, repeat_one: bool) {
        if self.readonly {
            return;
        }
        let r = self.selected_lines();
        let first = self.line(r.start);
        let last = self.line(r.end);
        let lines = &self.index.lines[first..=last];
        let relevant = |line: &&Line| match line.kind {
            Kind::Empty => first == last,
            Kind::Plain | Kind::Quote | Kind::Alert(_) | Kind::Item | Kind::Image(_) => true,
            Kind::Heading(_) => line.prefix > 0,
            _ => false,
        };
        let undo = lines.iter().filter(relevant).all(|l| style.matches(l));
        let mut edits = Vec::new();
        let mut levels: Vec<(usize, usize)> = Vec::new();
        for line in lines.iter().filter(relevant) {
            let s = &line.raw;
            let indent = s.len() - s.trim_start().len();
            if style == ListStyle::Quote {
                let pos = line.start + indent;
                if undo {
                    let start = indent + s[indent..].chars().next().unwrap().len_utf8();
                    let end = start + usize::from(s[start..].starts_with([' ', '\t']));
                    edits.push((pos..line.start + end, String::new()));
                } else if !style.matches(line) {
                    edits.push((pos..pos, "> ".into()));
                }
                continue;
            }
            let pref = line.list().unwrap_or(Prefix {
                len: indent,
                marker: None,
                task: None,
                number: None,
            });
            let marker = pref.marker.unwrap_or(pref.len);
            let start = line.start + marker;
            let end = line.start + pref.len;
            let is_task = pref.task.is_some();
            if undo {
                // Keep task status when removing an ordered marker. An
                // ordered task can also drop just its checkbox.
                if is_task && style == ListStyle::Ordered {
                    let len = s[marker..].bytes().take_while(u8::is_ascii_digit).count() + 1;
                    edits.push((start..start + len, bullet.to_string()));
                } else if is_task && pref.number.is_some() && style == ListStyle::Task {
                    let check = pref.task.unwrap();
                    let offset = s[..check].char_indices().next_back().unwrap().0;
                    edits.push((line.start + offset..end, String::new()));
                } else {
                    edits.push((start..end, String::new()))
                }
            } else if style == ListStyle::Task {
                if !is_task {
                    let add = if pref.marker.is_none() {
                        format!("{bullet} [ ] ")
                    } else {
                        "[ ] ".into()
                    };
                    edits.push((end..end, add))
                }
            } else {
                let depth = s[..marker]
                    .chars()
                    .map(|c| if c == '\t' { 4 } else { 1 })
                    .sum::<usize>();
                while levels.last().is_some_and(|(d, _)| *d > depth) {
                    levels.pop();
                }
                let number = if let Some((_, n)) = levels.last_mut().filter(|(d, _)| *d == depth) {
                    *n = n.saturating_add(1);
                    *n
                } else {
                    let n = pref.number.map_or(1, |(n, _)| n);
                    levels.push((depth, n));
                    n
                };
                if style == ListStyle::Ordered && pref.number.is_some() {
                    continue;
                }
                if style == ListStyle::Bullet && pref.marker.is_some() && pref.number.is_none() {
                    // Explicitly choosing a plain bullet on a task removes
                    // the checkbox only. Keep the existing bullet and gap.
                    if let Some(check) = pref.task {
                        let offset = s[..check].char_indices().next_back().unwrap().0;
                        edits.push((line.start + offset..end, String::new()));
                    }
                    continue;
                }
                let mut sign = if style == ListStyle::Ordered {
                    if repeat_one {
                        "1.".into()
                    } else {
                        format!("{number}.")
                    }
                } else {
                    bullet.to_string()
                };
                let len = if pref.marker.is_some() {
                    s[marker..].bytes().take_while(u8::is_ascii_digit).count() + 1
                } else {
                    sign.push(' ');
                    0
                };
                edits.push((start..start + len, sign))
            }
        }
        self.markers(edits)
    }
    pub fn task_status(&mut self, checked: Option<bool>) {
        if self.readonly {
            return;
        }
        let range = self.selected_lines();
        let mut edits = Vec::new();
        for l in &self.index.lines[self.line(range.start)..=self.line(range.end)] {
            if let Some(pos) = l.list().and_then(|p| p.task) {
                let old = l.raw.as_bytes()[pos] != b' ';
                if checked != Some(old) {
                    let p = l.start + pos;
                    edits.push((p..p + 1, if old { " ".into() } else { "x".into() }))
                }
            }
        }
        self.markers(edits)
    }
    pub fn indent(&mut self, outdent: bool, n: usize) {
        if self.readonly {
            return;
        }
        let pad = if n == 0 { "\t".into() } else { " ".repeat(n) };
        let r = self.selected_lines();
        let mut edits = Vec::new();
        for line in &self.index.lines[self.line(r.start)..=self.line(r.end)] {
            let quote = quote_end(line);
            let s = &line.raw[quote..];
            let p = line.start + quote;
            if outdent {
                let count = if s.starts_with('\t') {
                    1
                } else {
                    s.bytes().take(pad.len()).take_while(|&b| b == b' ').count()
                };
                if count != 0 {
                    edits.push((p..p + count, String::new()))
                }
            } else if !s.is_empty() || self.sel.empty() {
                edits.push((p..p, pad.clone()))
            }
        }
        self.markers(edits)
    }
}
