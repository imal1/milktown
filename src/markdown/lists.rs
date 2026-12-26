//! Numbering belongs to the view. Repeated "1." markers and mixed indentation
//! stay in the original source.
use super::{Kind, Line};

#[derive(Default)]
pub struct Sequences {
    stack: Vec<Frame>,
    strict: bool,
    quotes: usize,
    separated: bool,
}

struct Frame {
    start: usize,
    indent: usize,
    content: usize,
    extra: usize,
    delimiter: char,
    number: usize,
    checked: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Marker {
    pub level: usize,
    pub number: usize,
    /// Computed parent list indentation in em, part of the row reuse key.
    pub outer: f32,
    pub(crate) indent: usize,
    pub(crate) continued: bool,
    pub(crate) checked: bool,
    /// An indented continuation consumes structural whitespace only.
    pub(crate) strip: usize,
    pub(crate) lazy_quote: usize,
    /// Spaces needed for a tolerant nested list in a CommonMark export.
    pub(crate) extra: usize,
}

fn columns(text: &str) -> usize {
    text.chars().fold(0, |col, c| {
        if c == '\t' {
            col + 4 - col % 4
        } else {
            col + 1
        }
    })
}

fn indent_end(text: &str, width: usize) -> usize {
    let mut end = 0;
    let mut col = 0;
    for (i, c) in text.char_indices() {
        if col >= width || !matches!(c, ' ' | '\t') {
            break;
        }
        col += if c == '\t' { 4 - col % 4 } else { 1 };
        end = i + c.len_utf8();
    }
    end
}

const QUOTES: [char; 4] = ['>', '》', '〉', '＞'];
/// Structural indentation starts after the last quote delimiter and its
/// optional single space. A task checkbox belongs to the item's content.
pub(crate) fn quote_end(prefix: &str) -> usize {
    let Some((index, c)) = prefix
        .char_indices()
        .rev()
        .find(|(_, c)| QUOTES.contains(c))
    else {
        return 0;
    };
    let end = index + c.len_utf8();
    end + usize::from(prefix[end..].starts_with([' ', '\t']))
}
fn marker_end(line: &str, prefix: &super::Prefix) -> usize {
    prefix
        .task
        .and_then(|i| line[..i].char_indices().next_back().map(|(i, _)| i))
        .unwrap_or(prefix.len)
}
pub(crate) fn continuation_prefix(line: &Line, prefix: &super::Prefix) -> String {
    let start = prefix.marker.unwrap_or(prefix.len);
    let mut out = line.raw[..start].to_owned();
    if prefix.marker.is_some() {
        let end = marker_end(&line.raw, prefix);
        let base = quote_end(&line.raw[..start]);
        let width = columns(&line.raw[base..end]) - columns(&line.raw[base..start]);
        out.push_str(&" ".repeat(width))
    }
    out
}

impl Sequences {
    pub fn new(strict: bool) -> Self {
        Self {
            strict,
            ..Self::default()
        }
    }
    pub(crate) fn parent(&self) -> Option<(usize, usize)> {
        self.stack.last().map(|f| (f.start, f.number))
    }
    pub fn advance(&mut self, line: &Line) -> Marker {
        let mut marker = Marker::default();
        if line.kind == Kind::Empty {
            if self.quotes == 0
                && !line.raw.is_empty()
                && let Some(frame) = self.stack.last()
                && columns(&line.raw) >= frame.content
            {
                marker.level = self.stack.len() - 1;
                marker.continued = true;
                marker.strip = indent_end(&line.raw, frame.content);
                marker.number = frame.number;
                marker.checked = frame.checked;
            }
            if self.quotes != 0 {
                self.quotes = 0;
                self.stack.clear()
            }
            self.separated = true;
            return marker;
        }
        let prefix = line.list();
        if prefix.is_none() && line.kind != Kind::Plain {
            self.stack.clear();
            self.quotes = 0;
            self.separated = false;
            return marker;
        }
        if prefix.is_none() && self.stack.is_empty() && self.quotes == 0 {
            self.separated = false;
            return marker;
        }
        let head = &line.raw[..line.prefix];
        let mut quotes = head.matches(QUOTES).count();
        if quotes == 0 && line.kind == Kind::Plain && !self.separated && self.quotes > 0 {
            quotes = self.quotes;
            marker.lazy_quote = quotes;
        }
        if quotes != self.quotes {
            self.stack.clear();
            self.quotes = quotes
        }
        let base = quote_end(head);
        let threshold = |parent: &Frame| {
            if self.strict {
                parent.content
            } else {
                parent.content.min(parent.indent + 2)
            }
        };
        let start = prefix.as_ref().and_then(|p| p.marker);
        let indent = columns(
            &line.raw[base..start.unwrap_or_else(|| {
                line.raw.len() - line.raw[base..].trim_start_matches([' ', '\t']).len()
            })],
        );
        let separated = std::mem::replace(&mut self.separated, false);
        if let (Some(prefix), Some(offset)) = (prefix, start) {
            while self.stack.last().is_some_and(|f| f.indent > indent) {
                self.stack.pop();
            }
            let sibling = if self.stack.last().is_some_and(|f| indent < threshold(f)) {
                self.stack.pop()
            } else {
                None
            };
            let code = line.raw[offset..]
                .trim_start_matches(|c: char| c.is_ascii_digit())
                .chars()
                .next()
                .unwrap_or('-');
            if let Some((initial, _)) = prefix.number {
                marker.number = sibling
                    .as_ref()
                    .filter(|f| f.delimiter == code)
                    .map_or(initial, |f| f.number.saturating_add(1));
            }
            marker.level = self.stack.len();
            // An insufficiently indented sibling keeps the indentation of
            // its list, so a later flush-left item still increments it.
            marker.indent = sibling.as_ref().map_or(indent, |s| s.indent);
            marker.extra = self
                .stack
                .last()
                .map_or(0, |f| (f.content + f.extra).saturating_sub(indent));
            let content = columns(&line.raw[base..marker_end(&line.raw, &prefix)]);
            self.stack.push(Frame {
                start: line.start,
                indent: marker.indent,
                content,
                extra: marker.extra,
                delimiter: code,
                number: marker.number,
                checked: prefix.task.is_some_and(|i| line.raw.as_bytes()[i] != b' '),
            });
            return marker;
        }
        if line.content().is_empty() {
            self.separated = true;
            return marker;
        }
        // Without a blank line a paragraph may continue lazily. A separate
        // paragraph must reach the item's content column in strict mode.
        if separated || indent > 0 {
            while self.stack.last().is_some_and(|f| indent < threshold(f)) {
                if !separated && self.stack.len() == 1 {
                    break;
                }
                self.stack.pop();
            }
        }
        if let Some(f) = self.stack.last() {
            marker.level = self.stack.len() - 1;
            marker.number = f.number;
            marker.continued = true;
            marker.checked = f.checked;
            marker.strip = base + indent_end(&line.raw[base..], f.content);
            if indent > 0 {
                marker.extra = (f.content + f.extra).saturating_sub(indent);
            }
        }
        marker
    }
}
pub fn label(style: &str, n: usize) -> String {
    let value = match style {
        "none" => return String::new(),
        "circle" => return "◦".into(),
        "square" => return "▪".into(),
        "disc" => return "•".into(),
        "decimal-leading-zero" => format!("{n:02}"),
        "upper-alpha" | "upper-latin" | "lower-alpha" | "lower-latin" if n > 0 => {
            let base = if style.starts_with("lower") {
                b'a'
            } else {
                b'A'
            };
            let mut chars = Vec::new();
            let mut k = n;
            while k > 0 {
                k -= 1;
                chars.push((base + (k % 26) as u8) as char);
                k /= 26
            }
            chars.into_iter().rev().collect()
        }
        "lower-roman" | "upper-roman" if (1..4000).contains(&n) => {
            let mut v = n;
            let mut roman = String::new();
            for (number, symbol) in [
                (1000, "M"),
                (900, "CM"),
                (500, "D"),
                (400, "CD"),
                (100, "C"),
                (90, "XC"),
                (50, "L"),
                (40, "XL"),
                (10, "X"),
                (9, "IX"),
                (5, "V"),
                (4, "IV"),
                (1, "I"),
            ] {
                while v >= number {
                    roman.push_str(symbol);
                    v -= number
                }
            }
            if style == "lower-roman" {
                roman.to_ascii_lowercase()
            } else {
                roman
            }
        }
        _ => n.to_string(),
    };
    value + "."
}

/// Resolve the list owner when splitting a continuation. Only keyboard block
/// commands need this lookup; layout and export already walk in source order.
impl super::Index {
    pub(crate) fn list_owner(&self, n: usize) -> Option<(&Line, usize)> {
        let mut first = n;
        while first > 0
            && matches!(
                self.lines[first - 1].kind,
                Kind::Plain | Kind::Quote | Kind::Alert(_) | Kind::Empty | Kind::Item
            )
        {
            if self.lines[first - 1].kind == Kind::Empty
                && self.lines[first].kind == Kind::Plain
                && !self.lines[first].raw.starts_with([' ', '\t'])
            {
                break;
            }
            first -= 1;
        }
        let mut seq = Sequences::new(self.strict);
        let mut last = Marker::default();
        for line in &self.lines[first..=n] {
            last = seq.advance(line)
        }
        if last.continued || self.lines[n].list().is_some_and(|p| p.marker.is_some()) {
            let (offset, number) = seq.parent()?;
            Some((&self.lines[self.line_at(offset)], number))
        } else {
            None
        }
    }
}
