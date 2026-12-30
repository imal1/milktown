pub mod links;
pub mod lists;
pub mod math;
pub mod punctuation;
use pulldown_cmark::{Event, Options, Parser, Tag};
use ropey::Rope;
use std::{collections::HashMap, ops::Range};

pub const BOLD: u32 = 1;
pub const ITALIC: u32 = 2;
pub const INLINE_CODE: u32 = 4;
pub const STRIKE: u32 = 8;
pub const UNDER: u32 = 16;
pub const MARK: u32 = 32;
pub const LINK: u32 = 64;
pub const SYNTAX: u32 = 128;
pub const SUB: u32 = 256;
pub const SUP: u32 = 512;
pub const MATH: u32 = 1024;
pub const IMAGE: u32 = 2048;
pub const COMMENT: u32 = 4096;
pub const SWAP: u32 = 8192;
pub const HTML: u32 = 16384;
pub const FOOT: u32 = 32768;
pub const ATTACHMENT: u32 = 1 << 16;
pub const BREAK: u32 = 1 << 17;
pub const TOKEN: u32 = 1 << 18;
const SMART: u32 = 1 << 19;

pub fn options() -> Options {
    Options::ENABLE_GFM
        | Options::ENABLE_TABLES
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_YAML_STYLE_METADATA_BLOCKS
        | Options::ENABLE_MATH
        | Options::ENABLE_SUBSCRIPT
        | Options::ENABLE_SUPERSCRIPT
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    Plain,
    Empty,
    Heading(u8),
    Quote,
    Alert(String),
    Item,
    Rule,
    Meta,
    Toc,
    Code(String),
    FenceStart(String),
    FenceEnd,
    MathStart,
    Math,
    MathEnd,
    MathSingle,
    Table,
    Delimiter,
    Image(String),
    Html,
    HtmlStart,
    HtmlBody,
    HtmlEnd,
    Setext,
    Reference,
}
impl Kind {
    pub fn code(&self) -> bool {
        matches!(self, Self::Code(_) | Self::FenceStart(_) | Self::FenceEnd)
    }
    pub fn fenced(&self) -> bool {
        self.code()
            || matches!(
                self,
                Self::MathStart
                    | Self::Math
                    | Self::MathEnd
                    | Self::Meta
                    | Self::HtmlStart
                    | Self::HtmlBody
                    | Self::HtmlEnd
            )
    }
    pub fn table(&self) -> bool {
        matches!(self, Self::Table | Self::Delimiter)
    }
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
enum Mode {
    #[default]
    Text,
    TableHeader,
    Code(char, usize, String),
    Math(&'static str),
    Yaml,
    Html(String),
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Decoration {
    pub outer: Range<usize>,
    pub inner: Range<usize>,
    pub flags: u32,
    pub value: String,
    continuation: Option<Box<Continuation>>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
struct Continuation {
    before: usize,
    after: usize,
    leading: usize,
    trailing: usize,
}
impl Decoration {
    // Keep the extra lengths relative to the row. Edits before this paragraph
    // can shift the whole paragraph without invalidating a cached decoration.
    pub fn ranges(&self, row: &Line) -> (Range<usize>, Range<usize>) {
        let mut outer = row.start + self.outer.start..row.start + self.outer.end;
        if let Some(c) = &self.continuation {
            outer.start -= c.before;
            outer.end += c.after;
            let inner = outer.start + c.leading..outer.end - c.trailing;
            (outer, inner)
        } else {
            (
                outer,
                row.start + self.inner.start..row.start + self.inner.end,
            )
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub start: usize,
    pub raw: String,
    pub eol: usize,
    pub kind: Kind,
    pub prefix: usize,
    pub marks: Vec<Decoration>,
    pub(crate) cell_ranges: Box<[Range<usize>]>,
    after: Mode,
}
impl Line {
    pub fn end(&self) -> usize {
        self.start + self.raw.len()
    }
    pub(crate) fn heading_title(&self, features: Features) -> Option<(u8, String)> {
        if let Kind::Heading(level) = self.kind {
            let title = project(self, None, self.prefix..self.raw.len(), features).text;
            Some((level, title.trim().to_owned()))
        } else {
            None
        }
    }
    pub fn content(&self) -> &str {
        &self.raw[self.prefix..]
    }
    pub fn list(&self) -> Option<Prefix> {
        if !matches!(self.kind, Kind::Item | Kind::Quote | Kind::Alert(_)) {
            return None;
        }
        ascii_prefix(&self.raw)
            .filter(|p| p.len == self.prefix)
            .or_else(|| list_prefix(&self.raw).filter(|p| p.len == self.prefix))
    }
    fn new(s: &str, start: usize) -> Self {
        let raw = s
            .strip_suffix("\r\n")
            .or_else(|| s.strip_suffix('\n'))
            .unwrap_or(s);
        Self {
            start,
            raw: raw.into(),
            eol: s.len() - raw.len(),
            kind: Kind::Plain,
            prefix: 0,
            marks: vec![],
            cell_ranges: Box::default(),
            after: Mode::Text,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Extensions {
    pub latex: bool,
    pub code_math: bool,
    pub auto_links: bool,
    pub alerts: bool,
}
impl Default for Extensions {
    fn default() -> Self {
        Self {
            latex: false,
            code_math: true,
            auto_links: true,
            alerts: true,
        }
    }
}
#[derive(Clone)]
pub struct Index {
    pub lines: Vec<Line>,
    // A new index and every edit get distinct generations, including undo and reload.
    pub(crate) generation: u64,
    predecessor: u64,
    affected: Range<usize>,
    references: HashMap<String, String>,
    pub(crate) strict: bool,
    pub(crate) remap: bool,
    pub(crate) extensions: Extensions,
}
fn generation() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static ID: AtomicU64 = AtomicU64::new(1);
    ID.fetch_add(1, Ordering::Relaxed)
}
/// A single-line YAML value with comments outside (possibly escaped) quotes.
/// Document paths must never include trailing comments or broken quotes.
pub(crate) fn metadata_scalar(raw: &str) -> Option<String> {
    let raw = raw.trim();
    if let Some(delimiter @ ('"' | '\'')) = raw.chars().next() {
        let mut chars = raw.char_indices().skip(1).peekable();
        while let Some((i, ch)) = chars.next() {
            if ch == '\\' && delimiter == '"' {
                chars.next()?;
            } else if ch == delimiter {
                if ch == '\'' && chars.next_if(|(_, c)| *c == '\'').is_some() {
                    continue;
                }
                let rest = &raw[i + 1..];
                if !rest.is_empty()
                    && !(rest.starts_with(char::is_whitespace)
                        && rest.trim_start().starts_with('#'))
                {
                    return None;
                }
                return if delimiter == '"' {
                    serde_json::from_str(&raw[..=i]).ok()
                } else {
                    Some(raw[1..i].replace("''", "'"))
                };
            }
        }
        return None;
    }
    let end = raw
        .match_indices('#')
        .find(|(i, _)| *i == 0 || raw[..*i].ends_with(char::is_whitespace))
        .map_or(raw.len(), |(i, _)| i);
    Some(raw[..end].trim_end().to_owned())
}

/// Return the front matter and the untouched body. Only unindented
/// delimiters end a YAML document. A scalar may contain a line of dashes.
pub fn split_metadata(source: &str) -> Option<(&str, &str)> {
    let source = source.strip_prefix('\u{feff}').unwrap_or(source);
    let (top, rest) = source.split_once('\n')?;
    if top.trim_end() != "---" {
        return None;
    }
    let mut i = 0;
    for line in rest.split_inclusive('\n') {
        if matches!(line.trim_end(), "---" | "...") {
            return Some((&rest[..i], &rest[i + line.len()..]));
        }
        i += line.len();
    }
    None
}
fn split_rows(s: &str, start: usize, final_chunk: bool) -> Vec<Line> {
    let mut pos = start;
    let mut rows = Vec::new();
    for line in s.split_inclusive('\n') {
        rows.push(Line::new(line, pos));
        pos += line.len()
    }
    if final_chunk && (s.is_empty() || s.ends_with('\n')) {
        rows.push(Line::new("", pos))
    }
    rows
}
impl Index {
    pub fn new(s: &str) -> Self {
        Self::with_rules(s, false)
    }
    pub fn with_rules(s: &str, strict: bool) -> Self {
        Self::with_options(s, strict, true)
    }
    pub fn with_options(s: &str, strict: bool, remap: bool) -> Self {
        Self::with_extensions(s, strict, remap, Extensions::default())
    }
    pub fn with_extensions(s: &str, strict: bool, remap: bool, extensions: Extensions) -> Self {
        let mut index = Index {
            extensions,
            strict,
            remap,
            lines: split_rows(s, 0, true),
            generation: generation(),
            predecessor: 0,
            affected: 0..0,
            references: HashMap::new(),
        };
        let count = index.lines.len();
        index.parse(0, count);
        index.decorate(0..count);
        index.refresh_references();
        index
    }
    pub fn line_at(&self, p: usize) -> usize {
        self.lines
            .partition_point(|l| l.start <= p)
            .saturating_sub(1)
    }
    // Reuse is safe only across one known edit. Classifying a fence or a table
    // can extend the changed interval beyond the bytes touched by the user.
    pub(crate) fn previous_line(&self, revision: u64, count: usize, n: usize) -> Option<usize> {
        if revision == self.generation {
            return Some(n);
        }
        if revision == 0 || revision != self.predecessor || self.affected.contains(&n) {
            return None;
        }
        if n < self.affected.start {
            return Some(n);
        }
        count.checked_sub(self.lines.len() - n)
    }
    pub fn changed(&mut self, text: &Rope, old: Range<usize>, inserted: usize) {
        let had_yaml = self.lines[0].kind == Kind::Meta;
        let first = self.line_at(old.start).saturating_sub(1);
        let after = (self.line_at(old.end) + 2).min(self.lines.len());
        let shift = inserted as isize - old.len() as isize;
        let start = self.lines[first].start;
        let end = self
            .lines
            .get(after)
            .map_or(text.len_bytes(), |l| l.start.saturating_add_signed(shift));
        let chunk = text.byte_slice(start..end);
        let rows = split_rows(&chunk.to_string(), start, after == self.lines.len());
        let last = first + rows.len();
        self.lines.splice(first..after, rows);
        if shift != 0 {
            for l in &mut self.lines[last..] {
                l.start = l.start.saturating_add_signed(shift)
            }
        }
        self.predecessor = self.generation;
        self.generation = generation();
        let begin = if self.has_yaml() != had_yaml {
            0
        } else {
            first.saturating_sub(1)
        };
        let end = self.parse(begin, last + 1);
        self.affected = self.decorate(begin..end);
        // A change in a fenced language or an open block comment can change
        // the colour of later source rows without changing their raw bytes.
        if self.lines[self.affected.start].kind.fenced() {
            self.affected.start = self.group(self.affected.start).start
        }
        let last = self.affected.end.saturating_sub(1);
        if self.lines[last].kind.fenced() {
            self.affected.end = self.group(last).end
        }
        if !self.references.is_empty()
            || self.lines[self.affected.clone()]
                .iter()
                .any(|l| l.kind == Kind::Reference)
        {
            self.refresh_references()
        }
    }
    fn has_yaml(&self) -> bool {
        self.lines[0].raw.trim_end() == "---"
            && self.lines[1..]
                .iter()
                .any(|l| matches!(l.raw.trim_end(), "---" | "..."))
    }
    fn parse(&mut self, first: usize, last: usize) -> usize {
        let mut mode = if first == 0 {
            Mode::Text
        } else {
            self.lines[first - 1].after.clone()
        };
        for i in first..self.lines.len() {
            let row = &self.lines[i];
            let next = self.lines.get(i + 1).map(|r| r.raw.as_str());
            let prev = i.checked_sub(1).map(|p| &self.lines[p]);
            let normalized =
                punctuation::map_rules(&row.raw, self.strict || mode != Mode::Text, self.remap);
            let (kind, prefix, after) = classify(
                &normalized.text,
                i == 0 && self.has_yaml(),
                prev,
                next,
                &mode,
                self.strict,
                self.extensions,
            );
            let prefix = normalized.source(prefix);
            if i >= last && row.kind == kind && row.prefix == prefix && row.after == after {
                return i;
            }
            let row = &mut self.lines[i];
            // Reuse cell boundaries for decoration, measurement, display
            // and navigation. Only lines reclassified here need scanning.
            row.cell_ranges = if kind.table() {
                cells(&row.raw).into_boxed_slice()
            } else {
                Box::default()
            };
            row.kind = kind;
            row.prefix = prefix;
            mode = after.clone();
            row.after = after;
        }
        self.lines.len()
    }
    fn decorate(&mut self, mut range: Range<usize>) -> Range<usize> {
        // An edit can join or split a paragraph. Both new halves must be
        // parsed together with any surviving continuation lines.
        while range.start > 0 && self.lines[range.start - 1].kind == Kind::Plain {
            range.start -= 1
        }
        while range.end < self.lines.len() && self.lines[range.end].kind == Kind::Plain {
            range.end += 1
        }
        let mut i = range.start;
        while i < range.end {
            let mut end = i + 1;
            if self.lines[i].kind == Kind::Plain {
                while end < range.end && self.lines[end].kind == Kind::Plain {
                    end += 1
                }
            }
            let row = &mut self.lines[i];
            if end == i + 1 {
                row.marks = if row.kind.fenced()
                    || matches!(
                        row.kind,
                        Kind::Empty
                            | Kind::Rule
                            | Kind::Setext
                            | Kind::MathSingle
                            | Kind::Delimiter
                    ) {
                    Vec::new()
                } else if row.kind == Kind::Table {
                    // Inline marks never continue across cell boundaries.
                    row.cell_ranges
                        .iter()
                        .filter(|r| !r.is_empty())
                        .flat_map(|r| {
                            decorations(
                                &row.raw[r.clone()],
                                r.start,
                                self.strict,
                                self.remap,
                                self.extensions,
                                &self.references,
                            )
                        })
                        .collect()
                } else {
                    decorations(
                        row.content(),
                        row.prefix,
                        self.strict,
                        self.remap,
                        self.extensions,
                        &self.references,
                    )
                };
                if matches!(row.kind, Kind::Heading(_)) && row.prefix > 0 {
                    let body = row.content().trim_end();
                    let clean = body.trim_end_matches('#');
                    if clean.len() != body.len() && clean.ends_with(char::is_whitespace) {
                        let end = row.prefix + clean.trim_end().len();
                        add_mark(
                            &mut row.marks,
                            end..row.raw.len(),
                            row.raw.len() - end,
                            0,
                            0,
                            String::new(),
                            &row.raw,
                        )
                    }
                }
            } else {
                let rows = &mut self.lines[i..end];
                let base = rows[0].start;
                let mut source = String::with_capacity(rows.last().unwrap().end() - base);
                for row in rows.iter_mut() {
                    if !source.is_empty() {
                        source.push_str(if row.start - base - source.len() == 2 {
                            "\r\n"
                        } else {
                            "\n"
                        })
                    }
                    source.push_str(&row.raw);
                    row.marks.clear();
                }
                for mark in decorations(
                    &source,
                    0,
                    self.strict,
                    self.remap,
                    self.extensions,
                    &self.references,
                ) {
                    let first = rows.partition_point(|l| l.end() - base <= mark.outer.start);
                    for row in &mut rows[first..] {
                        let start = row.start - base;
                        if start >= mark.outer.end {
                            break;
                        }
                        let end = row.end() - base;
                        let clamp = |r: &Range<usize>| {
                            r.start.clamp(start, end) - start..r.end.clamp(start, end) - start
                        };
                        let mut local = mark.clone();
                        local.outer = clamp(&mark.outer);
                        local.inner = clamp(&mark.inner);
                        if local.outer.len() != mark.outer.len() {
                            local.continuation = Some(Box::new(Continuation {
                                before: start.saturating_sub(mark.outer.start),
                                after: mark.outer.end.saturating_sub(end),
                                leading: mark.inner.start - mark.outer.start,
                                trailing: mark.outer.end - mark.inner.end,
                            }))
                        }
                        row.marks.push(local);
                    }
                }
            }
            i = end
        }
        range
    }
    pub fn outline(&self) -> Vec<(usize, u8, String)> {
        self.outline_with(Features::default())
    }
    pub(crate) fn outline_with(&self, features: Features) -> Vec<(usize, u8, String)> {
        self.lines
            .iter()
            .filter_map(|l| {
                let (level, title) = l.heading_title(features)?;
                Some((l.start, level, title))
            })
            .collect()
    }
    pub fn paragraph(&self, n: usize) -> Range<usize> {
        let mut r = self.group(n);
        let ls = &self.lines;
        if ls[n].kind == Kind::Plain {
            while r.start > 0 && ls[r.start - 1].kind == Kind::Plain {
                r.start -= 1
            }
            while r.end < ls.len() && ls[r.end].kind == Kind::Plain {
                r.end += 1
            }
        } else if ls[n].kind == Kind::Setext && n > 0 {
            r.start = n - 1
        } else if matches!(ls[n].kind, Kind::Heading(_))
            && r.end < ls.len()
            && ls[r.end].kind == Kind::Setext
        {
            r.end += 1
        }
        r
    }
    pub fn group(&self, n: usize) -> Range<usize> {
        let k = &self.lines[n].kind;
        let mut a = n;
        let mut b = n + 1;
        if k.table() || matches!(k, Kind::Meta) {
            let is = |k2: &Kind| {
                if k.table() {
                    k2.table()
                } else {
                    matches!(k2, Kind::Meta)
                }
            };
            while a > 0 && is(&self.lines[a - 1].kind) {
                a -= 1
            }
            while b < self.lines.len() && is(&self.lines[b].kind) {
                b += 1
            }
        } else if k.fenced() {
            while a > 0 && !matches!(self.lines[a - 1].after, Mode::Text) {
                a -= 1;
            }
            while b < self.lines.len() && !matches!(self.lines[b - 1].after, Mode::Text) {
                b += 1;
            }
        }
        a..b
    }
    fn refresh_references(&mut self) {
        let mut refs = HashMap::new();
        for line in self.lines.iter().filter(|l| l.kind == Kind::Reference) {
            let mapped = punctuation::map_rules(&line.raw, self.strict, self.remap);
            let Some((start, rest)) = mapped
                .text
                .trim_start()
                .strip_prefix('[')
                .and_then(|s| s.split_once("]:"))
            else {
                continue;
            };
            let id = reference_key(start);
            if id.is_empty() || id.starts_with('^') || id.contains(']') {
                continue;
            }
            let rest = rest.trim();
            let url = rest
                .strip_prefix('<')
                .and_then(|s| s.split_once('>'))
                .map(|(s, _)| s)
                .or_else(|| rest.split_whitespace().next())
                .unwrap_or("");
            if !url.is_empty() {
                refs.entry(id).or_insert_with(|| url.to_owned());
            }
        }
        if self.references == refs {
            return;
        }
        self.references = refs;
        self.affected = self.decorate(0..self.lines.len())
    }
    pub fn resolve_ref(&self, id: &str) -> Option<&str> {
        self.references.get(&reference_key(id)).map(String::as_str)
    }
}
fn reference_key(id: &str) -> String {
    id.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

pub fn alert_title(s: &str) -> Option<&'static str> {
    let name = s.trim().strip_prefix("[!")?.strip_suffix(']')?;
    ["NOTE", "TIP", "IMPORTANT", "WARNING", "CAUTION"]
        .into_iter()
        .find(|key| key.eq_ignore_ascii_case(name))
}
pub fn alert_style(kind: &str) -> (u32, &'static str, &'static str) {
    match kind {
        "TIP" => (0x238636, "lightbulb", "Tip"),
        "IMPORTANT" => (0x8250df, "exclamationmark.bubble", "Important"),
        "WARNING" => (0xad7100, "exclamationmark.triangle", "Warning"),
        "CAUTION" => (0xcd3438, "exclamationmark.octagon", "Caution"),
        _ => (0x0969da, "info.circle", "Note"),
    }
}
fn classify(
    s: &str,
    yaml: bool,
    prev: Option<&Line>,
    next: Option<&str>,
    mode: &Mode,
    strict: bool,
    extensions: Extensions,
) -> (Kind, usize, Mode) {
    let t = s.trim_start();
    let indent = s.len() - t.len();
    let tail = t.trim_end();
    let normal = |k| (k, 0, Mode::Text);
    match mode {
        Mode::TableHeader => return normal(Kind::Delimiter),
        Mode::Yaml => {
            return (
                Kind::Meta,
                0,
                if indent == 0 && matches!(tail, "---" | "...") {
                    Mode::Text
                } else {
                    Mode::Yaml
                },
            );
        }
        Mode::Math(close) => {
            return if tail == *close {
                normal(Kind::MathEnd)
            } else {
                (Kind::Math, 0, mode.clone())
            };
        }
        Mode::Code(c, n, language) => {
            if tail.len() >= *n && tail.chars().all(|x| x == *c) {
                return normal(Kind::FenceEnd);
            }
            return (Kind::Code(language.clone()), 0, mode.clone());
        }
        Mode::Html(close) => {
            return if t.to_ascii_lowercase().contains(close) {
                normal(Kind::HtmlEnd)
            } else {
                (Kind::HtmlBody, 0, mode.clone())
            };
        }
        Mode::Text => (),
    }
    if yaml {
        return (Kind::Meta, 0, Mode::Yaml);
    }
    if t.is_empty() {
        return normal(Kind::Empty);
    }
    // Only the first row after a matching header is structural. A later
    // row containing only dashes is user data, even when it looks identical.
    if t.contains('|') {
        if prev.is_some_and(|p| p.kind.table()) && table_width(t).is_some() {
            return normal(Kind::Table);
        }
        if let Some(w) = next.and_then(delimiter_width)
            && table_width(t) == Some(w)
        {
            return (Kind::Table, 0, Mode::TableHeader);
        }
    }
    if t.starts_with("```") || t.starts_with("~~~") {
        let c = t.chars().next().unwrap();
        let n = t.chars().take_while(|&x| x == c).count();
        let lang = t[n..].trim().to_string();
        return (
            Kind::FenceStart(lang.clone()),
            indent + n,
            Mode::Code(c, n, lang),
        );
    }
    if tail == "$$" {
        return (Kind::MathStart, 0, Mode::Math("$$"));
    }
    if extensions.latex && tail.starts_with(r"\[") {
        if tail.len() == 2 {
            return (Kind::MathStart, 0, Mode::Math(r"\]"));
        }
        if tail.len() >= 4 && tail.ends_with(r"\]") && !math::escaped_at(tail, tail.len() - 2) {
            return normal(Kind::MathSingle);
        }
    }
    if tail.starts_with("$$") && tail.ends_with("$$") && tail.len() >= 4 {
        return normal(Kind::MathSingle);
    }
    if t.starts_with('<') {
        let lower = tail.to_ascii_lowercase();
        if lower.starts_with("<img ")
            && tail.find('>') == Some(tail.len() - 1)
            && let Some(src) = attr(t, "src")
        {
            return normal(Kind::Image(decode_attr(src)));
        }
        for name in [
            "video",
            "audio",
            "iframe",
            "table",
            "p",
            "figure",
            "div",
            "center",
            "details",
            "svg",
            "blockquote",
            "section",
            "h1",
            "h2",
            "h3",
            "h4",
            "h5",
            "h6",
            "pre",
            "ul",
            "ol",
            "hr",
            "address",
            "article",
            "style",
            "script",
            "!--",
        ] {
            if !lower
                .strip_prefix('<')
                .and_then(|v| v.strip_prefix(name))
                .is_some_and(|rest| name == "!--" || rest.starts_with(['>', ' ', '/']))
            {
                continue;
            }
            let close = if name == "!--" {
                "-->".into()
            } else {
                format!("</{name}>")
            };
            if lower.contains(&close) || tail.ends_with("/>") || name == "hr" {
                return normal(Kind::Html);
            }
            if next.is_some() {
                return (Kind::HtmlStart, 0, Mode::Html(close));
            }
            return normal(Kind::Html);
        }
    }
    if tail.eq_ignore_ascii_case("[toc]") {
        return normal(Kind::Toc);
    }
    if t.starts_with("![")
        && let Some((Event::Start(Tag::Image { dest_url, .. }), r)) =
            Parser::new(tail).into_offset_iter().nth(1)
        && r.end == tail.len()
    {
        return normal(Kind::Image(dest_url.to_string()));
    }
    if t.starts_with('[') && t.contains("]:") {
        return normal(Kind::Reference);
    }
    let count = t.bytes().take_while(|&x| x == b'#').count();
    if (1..=6).contains(&count) {
        let spaced = t[count..].starts_with([' ', '\t']);
        if spaced || !strict && tail.len() > count {
            return (
                Kind::Heading(count as u8),
                indent + count + usize::from(spaced),
                Mode::Text,
            );
        }
    }
    if setext(tail).is_some()
        && prev.is_some_and(|l| matches!(l.kind, Kind::Heading(_)) && l.prefix == 0)
    {
        return normal(Kind::Setext);
    }
    if ['*', '-', '_'].iter().any(|&c| {
        tail.chars().filter(|&ch| ch == c).count() >= 3
            && tail.chars().all(|ch| ch == c || ch == ' ')
    }) {
        return normal(Kind::Rule);
    }
    if let Some(list) = ascii_prefix(s) {
        if t.starts_with('>') {
            let after = &s[list.len..];
            if extensions.alerts
                && let Some(title) = alert_title(after)
            {
                return (Kind::Alert(title.to_owned()), list.len, Mode::Text);
            }
            if let Some(Line {
                kind: Kind::Alert(name),
                ..
            }) = prev
            {
                return (Kind::Alert(name.clone()), list.len, Mode::Text);
            }
            return (Kind::Quote, list.len, Mode::Text);
        }
        return (Kind::Item, list.len, Mode::Text);
    }
    if let Some(h) = next.and_then(|s| setext(s.trim())) {
        return normal(Kind::Heading(h));
    }
    normal(Kind::Plain)
}
fn setext(s: &str) -> Option<u8> {
    if s.is_empty() {
        return None;
    }
    if s.bytes().all(|c| c == b'=') {
        Some(1)
    } else if s.bytes().all(|c| c == b'-') {
        Some(2)
    } else {
        None
    }
}
pub fn attr<'a>(s: &'a str, key: &str) -> Option<&'a str> {
    attribute(s, key, false)
}
pub(crate) fn has_attr(s: &str, key: &str) -> bool {
    attribute(s, key, true).is_some()
}
fn attribute<'a>(s: &'a str, key: &str, include_boolean: bool) -> Option<&'a str> {
    let mut a = s.trim_start().strip_prefix('<')?;
    a = &a[a.find(char::is_whitespace)?..];
    loop {
        a = a.trim_start();
        if a.is_empty() || a.starts_with(['>', '/']) {
            return None;
        }
        let end = a.find(|c: char| c.is_whitespace() || matches!(c, '=' | '>' | '/'))?;
        if end == 0 {
            return None;
        }
        let name = &a[..end];
        a = a[end..].trim_start();
        let Some(rest) = a.strip_prefix('=') else {
            if include_boolean && name.eq_ignore_ascii_case(key) {
                return Some("");
            }
            continue;
        };
        a = rest.trim_start();
        let quote = a.chars().next()?;
        let value = if matches!(quote, '\'' | '"' | '“' | '‘' | '「' | '『') {
            let end = match quote {
                '“' => '”',
                '‘' => '’',
                '「' => '」',
                '『' => '』',
                x => x,
            };
            let (value, tail) = a[quote.len_utf8()..].split_once(end)?;
            a = tail;
            value
        } else {
            let end = a
                .find(|c: char| c.is_whitespace() || c == '>')
                .unwrap_or(a.len());
            let value = &a[..end];
            a = &a[end..];
            value
        };
        if key.eq_ignore_ascii_case(name) {
            return Some(value);
        }
    }
}
pub fn decode_attr(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
}
pub fn image_size(s: &str, natural: (f32, f32), max: f32) -> (f32, f32) {
    let style = attr(s, "style").unwrap_or("");
    let get = |name: &str| {
        let value = style
            .split(';')
            .filter_map(|prop| prop.split_once(':'))
            .rev()
            .find(|(k, _)| k.trim().eq_ignore_ascii_case(name))
            .map(|(_, v)| v.trim())
            .or_else(|| attr(s, name))?;
        let v = value
            .trim_end_matches('%')
            .trim_end_matches("px")
            .parse::<f32>()
            .ok()?;
        if !v.is_finite() || v <= 0. {
            return None;
        }
        Some(if value.ends_with('%') {
            v * 0.01 * if name == "zoom" { 1. } else { max }
        } else {
            v
        })
    };
    let (w, h) = natural;
    let ratio = w.max(1.) / h.max(1.);
    let width = get("width")
        .unwrap_or_else(|| get("height").map_or(w, |v| v * ratio))
        .max(1.);
    let height = get("height").unwrap_or(width / ratio);
    let scale = get("zoom").unwrap_or(1.).min(max.max(1.) / width);
    (
        (width * scale).clamp(1., max.max(1.)),
        (height * scale).clamp(1., 32000.),
    )
}
#[derive(Debug)]
pub struct Prefix {
    pub len: usize,
    pub marker: Option<usize>,
    pub task: Option<usize>,
    pub number: Option<(usize, usize)>,
}
impl Prefix {
    pub fn next(&self, line: &str) -> String {
        let mut p = line[..self.len].to_string();
        if let Some(i) = self.task {
            p.replace_range(i..i + 1, " ")
        }
        if let Some((n, offset)) = self.number {
            let len = line[offset..]
                .bytes()
                .take_while(u8::is_ascii_digit)
                .count();
            p.replace_range(offset..offset + len, &n.saturating_add(1).to_string());
        }
        p
    }
}
pub fn list_prefix(s: &str) -> Option<Prefix> {
    let mapped = punctuation::map(s, false);
    let mut prefix = ascii_prefix(&mapped.text)?;
    prefix.len = mapped.source(prefix.len);
    prefix.task = prefix.task.map(|p| mapped.source(p));
    prefix.number = prefix.number.map(|(n, p)| (n, mapped.source(p)));
    prefix.marker = prefix.marker.map(|p| mapped.source(p));
    Some(prefix)
}
fn ascii_prefix(s: &str) -> Option<Prefix> {
    let t = s.trim_start();
    let indent = s.len() - t.len();
    let quoted = t.starts_with('>');
    let start = indent
        + if quoted {
            t.bytes()
                .take_while(|&x| matches!(x, b'>' | b' ' | b'\t'))
                .count()
        } else {
            0
        };
    let t = &s[start..];
    let marker = t.bytes().take_while(u8::is_ascii_digit).count();
    let mut p = Prefix {
        len: start,
        task: None,
        number: None,
        marker: Some(start),
    };
    if marker > 0 && t[marker..].starts_with(['.', ')']) && t[marker + 1..].starts_with([' ', '\t'])
    {
        p.number = Some((t[..marker].parse().ok()?, start));
        p.len += marker + 2;
    } else if t.starts_with(['-', '+', '*']) && t[1..].starts_with([' ', '\t']) {
        p.len += 2;
    } else if quoted {
        p.marker = None;
        return Some(p);
    } else {
        return None;
    }
    p.len += s[p.len..]
        .bytes()
        .take_while(|b| matches!(b, b' ' | b'\t'))
        .count();
    if s[p.len..].starts_with("[ ] ")
        || s[p.len..].starts_with("[x] ")
        || s[p.len..].starts_with("[X] ")
    {
        p.task = Some(p.len + 1);
        p.len += 4
    }
    Some(p)
}

pub(crate) fn cell_bounds(s: &str) -> Vec<Range<usize>> {
    let raw = s.trim();
    let off = s.len() - s.trim_start().len();
    let mut cells = Vec::new();
    let mut prev = usize::from(raw.starts_with('|'));
    // Use matched code spans, including multi-backtick delimiters. A
    // half-typed backtick must not swallow the rest of an existing table.
    let mut code = raw.contains('`').then(|| {
        Parser::new(raw)
            .into_offset_iter()
            .filter_map(|(event, r)| matches!(event, Event::Code(_)).then_some(r))
            .peekable()
    });
    let mut escape = false;
    for (i, ch) in raw.char_indices() {
        if escape {
            escape = false;
            continue;
        }
        if ch == '\\' {
            escape = true;
            continue;
        }
        if ch != '|' || i < prev {
            continue;
        }
        if let Some(spans) = &mut code {
            while spans.peek().is_some_and(|span| span.end <= i) {
                spans.next();
            }
            if spans.peek().is_some_and(|span| span.contains(&i)) {
                continue;
            }
        }
        cells.push(off + prev..off + i);
        prev = i + 1
    }
    if prev < raw.len() || cells.is_empty() {
        cells.push(off + prev..off + raw.len())
    }
    cells
}

pub fn cells(s: &str) -> Vec<Range<usize>> {
    let mut cells = cell_bounds(s);
    for r in &mut cells {
        let v = &s[r.clone()];
        let lead = v.len() - v.trim_start().len();
        if lead == v.len() {
            let mut midpoint = lead / 2;
            while !v.is_char_boundary(midpoint) {
                midpoint -= 1
            }
            r.start += midpoint;
            r.end = r.start
        } else {
            r.start += lead;
            r.end = r.start + v.trim().len()
        }
    }
    cells
}
fn table_width(s: &str) -> Option<usize> {
    let raw = s.trim();
    let ranges = cell_bounds(raw);
    (ranges.len() > 1 || ranges[0] != (0..raw.len())).then_some(ranges.len())
}

fn delimiter_width(s: &str) -> Option<usize> {
    if !s.contains('|') || !s.trim_start().starts_with(['|', ':', '-']) {
        return None;
    }
    let columns = cells(s);
    columns
        .iter()
        .all(|r| {
            let cell = &s[r.clone()];
            let chunk = cell.strip_prefix(':').unwrap_or(cell);
            let chunk = chunk.strip_suffix(':').unwrap_or(chunk);
            !chunk.is_empty() && chunk.bytes().all(|x| x == b'-')
        })
        .then_some(columns.len())
}

pub fn emojis() -> &'static [(&'static str, &'static str)] {
    static TABLE: std::sync::OnceLock<Vec<(&str, &str)>> = std::sync::OnceLock::new();
    TABLE.get_or_init(|| {
        include_str!("../assets/emoji.tsv")
            .lines()
            .filter_map(|l| l.split_once('\t'))
            .collect()
    })
}
pub fn emoji(name: &str) -> Option<&'static str> {
    let data = emojis();
    data.binary_search_by_key(&name, |item| item.0)
        .ok()
        .map(|i| data[i].1)
}
fn add_mark(
    out: &mut Vec<Decoration>,
    r: Range<usize>,
    left: usize,
    right: usize,
    f: u32,
    value: String,
    s: &str,
) {
    if r.len() < left + right
        || !s.is_char_boundary(r.start + left)
        || !s.is_char_boundary(r.end - right)
    {
        return;
    }
    out.push(Decoration {
        inner: r.start + left..r.end - right,
        outer: r,
        flags: f,
        value,
        continuation: None,
    })
}
fn decorations(
    text: &str,
    base: usize,
    strict: bool,
    remap: bool,
    extensions: Extensions,
    refs: &HashMap<String, String>,
) -> Vec<Decoration> {
    // Substitute equal-width ASCII in the parser input. This keeps markup on either
    // side connected while leaving TeX punctuation and original offsets untouched.
    let formulas = if extensions.latex {
        math::inline_latex(text)
    } else {
        Vec::new()
    };
    let masked;
    let original = text;
    let text = if formulas.is_empty() {
        text
    } else {
        let mut bytes = text.as_bytes().to_vec();
        for r in &formulas {
            bytes[r.clone()].fill(b'x');
        }
        masked = String::from_utf8(bytes).unwrap();
        &masked
    };
    let normalized = punctuation::map_rules(text, strict, remap);
    if formulas.is_empty() && matches!(normalized.text, std::borrow::Cow::Borrowed(_)) {
        return marks(text, base, refs, extensions.auto_links);
    }
    let mut data = marks(&normalized.text, 0, refs, extensions.auto_links);
    for mark in &mut data {
        for range in [&mut mark.inner, &mut mark.outer] {
            normalized.range(range);
            range.start += base;
            range.end += base;
        }
    }
    if !formulas.is_empty() {
        for r in formulas {
            let inner = r.start + 2..r.end - 2;
            data.push(Decoration {
                outer: base + r.start..base + r.end,
                inner: base + inner.start..base + inner.end,
                flags: MATH,
                value: original[inner].trim().to_owned(),
                continuation: None,
            });
        }
        data.sort_by_key(|m| m.outer.start);
    }
    data
}
fn marks(
    s: &str,
    base: usize,
    references: &HashMap<String, String>,
    auto_links: bool,
) -> Vec<Decoration> {
    let mut out = Vec::new();
    if s.is_empty() {
        return out;
    }
    let mut anchor = None;
    let lookup = |broken: pulldown_cmark::BrokenLink<'_>| {
        let key = reference_key(&broken.reference);
        if !key.starts_with('^')
            && let Some(url) = references.get(&key)
        {
            return Some((
                pulldown_cmark::CowStr::from(url.clone()),
                pulldown_cmark::CowStr::Borrowed(""),
            ));
        }
        None
    };
    for (e, mut r) in Parser::new_with_broken_link_callback(
        s,
        options() | Options::ENABLE_SMART_PUNCTUATION,
        Some(lookup),
    )
    .into_offset_iter()
    {
        if let Event::Start(Tag::Link { link_type, .. } | Tag::Image { link_type, .. }) = &e
            && matches!(
                link_type,
                pulldown_cmark::LinkType::Collapsed | pulldown_cmark::LinkType::CollapsedUnknown
            )
            && s[r.end..].starts_with("[]")
            && !s[r.clone()].ends_with("[]")
        {
            r.end += 2
        }
        let raw = &s[r.clone()];
        let (l, h, f, v) = match e {
            Event::Start(Tag::Emphasis) => (1, 1, ITALIC, String::new()),
            Event::Start(Tag::Strong) => (2, 2, BOLD, String::new()),
            Event::Start(Tag::Strikethrough) => {
                let n = if raw.starts_with("~~") { 2 } else { 1 };
                (n, n, if n == 1 { SUB } else { STRIKE }, String::new())
            }
            Event::Start(Tag::Superscript) => (1, 1, SUP, String::new()),
            Event::Start(Tag::Subscript) => (1, 1, SUB, String::new()),
            Event::Start(Tag::Link { dest_url, .. })
            | Event::Start(Tag::Image { dest_url, .. }) => {
                let img = raw.starts_with("![");
                if raw.starts_with('<') {
                    (1, 1, LINK, dest_url.into_string())
                } else {
                    let end = raw
                        .rfind("](")
                        .or_else(|| raw.rfind("]["))
                        .or_else(|| raw.rfind(']'))
                        .unwrap_or(raw.len());
                    (
                        1 + usize::from(img),
                        raw.len() - end,
                        if img { IMAGE | LINK } else { LINK },
                        dest_url.into_string(),
                    )
                }
            }
            Event::Code(_) => {
                let n = raw.bytes().take_while(|&c| c == 96).count();
                let padded = raw.get(n..raw.len().saturating_sub(n)).is_some_and(|body| {
                    body.starts_with(' ')
                        && body.ends_with(' ')
                        && !body.trim_matches(' ').is_empty()
                });
                let width = n + usize::from(padded);
                (width, width, INLINE_CODE, String::new())
            }
            Event::InlineMath(v) => {
                let legacy = s.as_bytes().get(r.end).is_some_and(u8::is_ascii_digit);
                (
                    1,
                    1,
                    if legacy { MATH | math::LEGACY } else { MATH },
                    v.into_string(),
                )
            }
            Event::DisplayMath(v) => (2, 2, MATH, v.into_string()),
            Event::FootnoteReference(v) => (2, 1, SUP | FOOT, v.into_string()),
            Event::Text(t) if punctuation::is_smart(raw, &t, true, true) => {
                (0, 0, SMART, t.into_string())
            }
            Event::Text(t) if raw.starts_with('&') && t.as_ref() != raw => {
                (0, 0, SWAP, t.into_string())
            }
            Event::InlineHtml(_) if raw.get(..3).is_some_and(|s| s.eq_ignore_ascii_case("<a ")) => {
                let dest = attr(raw, "href").map(decode_attr);
                if let Some(name) = links::anchor_id(raw) {
                    add_mark(&mut out, r.clone(), r.len(), 0, HTML, name, s)
                } else if dest.is_none() {
                    add_mark(&mut out, r.clone(), r.len(), 0, HTML, String::new(), s)
                }
                anchor = Some((r, dest));
                continue;
            }
            Event::InlineHtml(_) if raw.eq_ignore_ascii_case("</a>") => {
                let Some((tag, dest)) = anchor.take() else {
                    continue;
                };
                if let Some(url) = dest {
                    add_mark(&mut out, tag.start..r.end, tag.len(), r.len(), LINK, url, s)
                } else {
                    add_mark(&mut out, r.clone(), r.len(), 0, HTML, String::new(), s)
                }
                continue;
            }
            Event::InlineHtml(_)
                if raw
                    .get(..5)
                    .is_some_and(|s| s.eq_ignore_ascii_case("<img ")) =>
            {
                if let Some(src) = attr(raw, "src") {
                    (raw.len(), 0, IMAGE | LINK, decode_attr(src))
                } else {
                    continue;
                }
            }
            Event::InlineHtml(_) if raw.starts_with("<!--") => (4, 3, COMMENT, String::new()),
            Event::InlineHtml(_)
                if matches!(
                    raw.to_ascii_lowercase().as_str(),
                    "<br>" | "<br/>" | "<br />"
                ) =>
            {
                (0, 0, BREAK, "\u{200b}".into())
            }
            _ => continue,
        };
        add_mark(&mut out, r, l, h, f, v, s);
    }
    let skip = |i: usize, items: &[Decoration]| {
        items
            .iter()
            .any(|d| d.flags & (INLINE_CODE | MATH | LINK | COMMENT) != 0 && d.outer.contains(&i))
    };
    for (l, r, flag) in [
        ("==", "==", MARK),
        ("<u>", "</u>", UNDER),
        ("<em>", "</em>", ITALIC),
        ("<i>", "</i>", ITALIC),
        ("<strong>", "</strong>", BOLD),
        ("<b>", "</b>", BOLD),
        ("<mark>", "</mark>", MARK),
        ("<sub>", "</sub>", SUB),
        ("<sup>", "</sup>", SUP),
        ("<del>", "</del>", STRIKE),
        ("<s>", "</s>", STRIKE),
        ("<kbd>", "</kbd>", INLINE_CODE),
        ("<code>", "</code>", INLINE_CODE),
    ] {
        let mut p = 0;
        while let Some(i) = s[p..].find(l).map(|i| i + p) {
            let a = i + l.len();
            p = a;
            if skip(i, &out) || s[..i].ends_with('\\') {
                continue;
            }
            let Some(j) = s[a..].find(r) else { break };
            p = a + j + r.len();
            if j > 0 {
                add_mark(&mut out, i..p, l.len(), r.len(), flag, String::new(), s)
            }
        }
    }
    for (delimiter, flag) in [('~', SUB), ('^', SUP)] {
        let mut last = None;
        for (i, _) in s.match_indices(delimiter) {
            if skip(i, &out)
                || s[..i].ends_with(['\\', delimiter])
                || s[i + 1..].starts_with(delimiter)
                || s[..i].ends_with('[')
                || out
                    .iter()
                    .any(|d| d.flags & (SUB | SUP | STRIKE | FOOT) != 0 && d.outer.contains(&i))
            {
                continue;
            }
            if let Some(start) = last {
                let text = &s[start + 1..i];
                if !text.is_empty() && !text.contains(char::is_whitespace) {
                    add_mark(&mut out, start..i + 1, 1, 1, flag, String::new(), s);
                    last = None;
                    continue;
                }
            }
            last = Some(i)
        }
    }
    for (i, _) in s.match_indices(':') {
        if skip(i, &out) {
            continue;
        }
        let rest = &s[i + 1..];
        let Some((name, _)) = rest.split_once(':') else {
            break;
        };
        if name.len() < 60
            && let Some(unicode) = emoji(name)
        {
            add_mark(
                &mut out,
                i..i + name.len() + 2,
                0,
                0,
                SWAP,
                unicode.into(),
                s,
            );
        }
    }
    for (i, _) in s.match_indices("[^") {
        if skip(i, &out)
            || out
                .iter()
                .any(|m| m.outer.start == i && m.flags & FOOT != 0)
        {
            continue;
        }
        if let Some((label, after)) = s[i + 2..].split_once(']')
            && !after.starts_with(':')
            && !label.is_empty()
        {
            add_mark(
                &mut out,
                i..i + label.len() + 3,
                2,
                1,
                FOOT | SUP,
                label.into(),
                s,
            )
        }
    }
    if auto_links {
        for needle in ["https://", "http://", "www."] {
            for (i, _) in s.match_indices(needle) {
                if skip(i, &out) || i > 0 && s.as_bytes()[i - 1].is_ascii_alphanumeric() {
                    continue;
                }
                let url = bare_url(&s[i..]);
                if url.len() > needle.len() {
                    add_mark(
                        &mut out,
                        i..i + url.len(),
                        0,
                        0,
                        LINK,
                        if needle == "www." {
                            format!("https://{url}")
                        } else {
                            url.into()
                        },
                        s,
                    )
                }
            }
        }
        for mail in links::emails(s) {
            if !skip(mail.start, &out) {
                let target = format!("mailto:{}", &s[mail.clone()]);
                add_mark(&mut out, mail, 0, 0, LINK, target, s)
            }
        }
    }
    for (i, _) in s.match_indices('\\') {
        if let Some(next) = s[i + 1..].chars().next()
            && next.is_ascii_punctuation()
            && !skip(i, &out)
            && !s[..i].ends_with('\\')
        {
            add_mark(&mut out, i..i + 2, 1, 0, 0, String::new(), s)
        }
    }
    if s.contains('$') {
        for r in math::legacy_ranges(s, &out) {
            let value = s[r.start + 1..r.end - 1].to_owned();
            add_mark(&mut out, r, 1, 1, MATH | math::LEGACY, value, s)
        }
    }
    for m in &mut out {
        m.inner.start += base;
        m.inner.end += base;
        m.outer.start += base;
        m.outer.end += base
    }
    out.sort_by_key(|m| m.outer.start);
    out
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Features {
    pub math: bool,
    pub legacy_math: bool,
    pub highlight: bool,
    pub sub: bool,
    pub sup: bool,
    pub emoji: bool,
    pub br: bool,
    pub quotes: bool,
    pub dashes: bool,
}
impl Default for Features {
    fn default() -> Self {
        Self {
            math: true,
            legacy_math: false,
            highlight: true,
            sub: true,
            sup: true,
            emoji: true,
            br: false,
            quotes: false,
            dashes: false,
        }
    }
}
#[derive(Clone, Debug)]
pub struct Span {
    pub src: Range<usize>,
    pub show: Range<usize>,
    pub flags: u32,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LetterCase {
    #[default]
    Original,
    Upper,
    Lower,
}

#[derive(Debug, Default, Clone)]
pub struct Projection {
    pub text: String,
    pub spans: Vec<Span>,
    pub range: Range<usize>,
}
impl Projection {
    pub fn raw(s: &str, r: Range<usize>, flags: u32) -> Self {
        Self {
            text: s.to_string(),
            spans: vec![Span {
                src: r.clone(),
                show: 0..s.len(),
                flags,
            }],
            range: r,
        }
    }
    /// Expand a code tab to the next stop as a single selectable source byte.
    /// Keep token styles on both sides of the stop in highlighted code.
    pub fn expand_tabs(&mut self, size: usize) {
        if !self.text.contains('\t') {
            return;
        }
        let stop = if size == 0 { 4 } else { size.min(16) };
        let raw = std::mem::take(&mut self.text);
        self.text.reserve(raw.len());
        let mut column = 0;
        for old in std::mem::take(&mut self.spans) {
            let part = &raw[old.show.clone()];
            if old.src.len() != part.len() || old.flags & (SWAP | ATTACHMENT) != 0 {
                let left = self.text.len();
                self.text.push_str(part);
                self.spans.push(Span {
                    show: left..self.text.len(),
                    ..old
                });
                column += part.chars().count();
                continue;
            }
            let mut i = 0;
            for end in part
                .match_indices('\t')
                .map(|(n, _)| n)
                .chain(std::iter::once(part.len()))
            {
                let left = self.text.len();
                if end > i {
                    let run = &part[i..end];
                    column += run.chars().count();
                    self.text.push_str(run);
                    self.spans.push(Span {
                        src: old.src.start + i..old.src.start + end,
                        show: left..self.text.len(),
                        flags: old.flags,
                    })
                }
                if end < part.len() {
                    let left = self.text.len();
                    let spaces = stop - column % stop;
                    column += spaces;
                    self.text.extend(std::iter::repeat_n(' ', spaces));
                    let tab = old.src.start + end;
                    self.spans.push(Span {
                        src: tab..tab + 1,
                        show: left..self.text.len(),
                        flags: old.flags | SWAP,
                    });
                }
                i = end + 1;
            }
        }
    }
    /// Generated text advances the painted caret without consuming any bytes.
    pub(crate) fn prepend_label(&mut self, label: &str) {
        if label.is_empty() {
            return;
        }
        self.text.insert_str(0, label);
        for span in &mut self.spans {
            span.show.start += label.len();
            span.show.end += label.len();
        }
        self.spans.insert(
            0,
            Span {
                src: self.range.start..self.range.start,
                show: 0..label.len(),
                flags: 0,
            },
        );
    }
    /// Apply a display-only transformation. Length-changing Unicode mappings
    /// keep a single source span, so clicking the second S in SS still maps
    /// to a boundary of the original ß. Source syntax is never case-folded.
    pub fn transform_case(&mut self, case: LetterCase) {
        if case == LetterCase::Original {
            return;
        }
        if self.text.is_ascii() {
            for span in &self.spans {
                if span.flags & (SYNTAX | ATTACHMENT | SWAP) != 0 {
                    continue;
                }
                let s = &mut self.text[span.show.clone()];
                if case == LetterCase::Upper {
                    s.make_ascii_uppercase()
                } else {
                    s.make_ascii_lowercase()
                }
            }
            return;
        }
        let original = std::mem::take(&mut self.text);
        self.text.reserve(original.len());
        let spans = std::mem::take(&mut self.spans);
        for span in spans {
            let raw = &original[span.show.clone()];
            let mut start = self.text.len();
            if span.flags & (SYNTAX | ATTACHMENT | SWAP) != 0 || span.src.len() != span.show.len() {
                self.text.push_str(raw);
                self.spans.push(Span {
                    show: start..self.text.len(),
                    ..span
                });
                continue;
            }
            let mut base = span.src.start;
            for (i, c) in raw.char_indices() {
                let old = self.text.len();
                if case == LetterCase::Upper {
                    self.text.extend(c.to_uppercase())
                } else {
                    self.text.extend(c.to_lowercase())
                }
                let mapped = &self.text[old..];
                if mapped.len() == c.len_utf8() && mapped.chars().count() == 1 {
                    continue;
                }
                let source = span.src.start + i;
                if start < old {
                    self.spans.push(Span {
                        src: base..source,
                        show: start..old,
                        flags: span.flags,
                    });
                }
                base = source + c.len_utf8();
                start = self.text.len();
                self.spans.push(Span {
                    src: source..base,
                    show: old..start,
                    flags: span.flags | SWAP,
                });
            }
            if start < self.text.len() || span.src.is_empty() {
                self.spans.push(Span {
                    src: base..span.src.end,
                    show: start..self.text.len(),
                    flags: span.flags,
                });
            }
        }
    }
    pub fn source_at(&self, d: usize) -> usize {
        if self.spans.is_empty() {
            return self.range.start;
        }
        let i = self.spans.partition_point(|sp| sp.show.end <= d);
        if let Some(sp) = self.spans.get(i)
            && sp.show.contains(&d)
        {
            let pos = d.saturating_sub(sp.show.start);
            return sp.src.start
                + if sp.show.len() == sp.src.len() && sp.flags & (ATTACHMENT | SWAP) == 0 {
                    pos
                } else if pos * 2 < sp.show.len() {
                    0
                } else {
                    sp.src.len()
                };
        }
        self.spans.last().unwrap().src.end
    }
    pub fn visible_at(&self, p: usize) -> usize {
        let i = self
            .spans
            .partition_point(|sp| sp.src.end <= p && sp.src.start < p);
        if let Some(sp) = self.spans.get(i) {
            if p <= sp.src.start {
                return if sp.src.is_empty() {
                    sp.show.end
                } else {
                    sp.show.start
                };
            }
            if p < sp.src.end {
                let diff = p - sp.src.start;
                return sp.show.start
                    + if sp.src.len() == sp.show.len() && sp.flags & (ATTACHMENT | SWAP) == 0 {
                        diff
                    } else if diff * 2 < sp.src.len() {
                        0
                    } else {
                        sp.show.len()
                    };
            }
        }
        self.text.len()
    }
    pub fn part(&self, range: Range<usize>) -> Self {
        let mut spans = Vec::new();
        let first = self.spans.partition_point(|s| s.show.end <= range.start);
        for sp in self.spans[first..]
            .iter()
            .take_while(|sp| sp.show.start < range.end)
        {
            let l = sp.show.start.max(range.start);
            let r = sp.show.end.min(range.end);
            let src = if sp.show.len() == sp.src.len() && sp.flags & (ATTACHMENT | SWAP) == 0 {
                sp.src.start + (l - sp.show.start)..sp.src.end - (sp.show.end - r)
            } else {
                sp.src.clone()
            };
            spans.push(Span {
                src,
                show: l - range.start..r - range.start,
                flags: sp.flags,
            });
        }
        Self {
            text: self.text[range.clone()].into(),
            spans,
            range: if range.start == 0 {
                self.range.start
            } else {
                self.source_at(range.start)
            }..if range.end == self.text.len() {
                self.range.end
            } else {
                self.source_at(range.end)
            },
        }
    }
}
pub fn project(
    l: &Line,
    caret: Option<usize>,
    range: Range<usize>,
    features: Features,
) -> Projection {
    project_at(l, caret.map(|p| l.start + p), range, features)
}
pub fn project_at(
    l: &Line,
    caret: Option<usize>,
    range: Range<usize>,
    features: Features,
) -> Projection {
    let valid = |m: &&Decoration| {
        m.outer.start >= range.start
            && m.outer.end <= range.end
            && match m.flags {
                SMART => punctuation::is_smart(
                    &l.raw[m.outer.clone()],
                    &m.value,
                    features.quotes,
                    features.dashes,
                ),
                MATH => features.math,
                _ if m.flags & math::LEGACY != 0 => features.math && features.legacy_math,
                MARK => features.highlight,
                SUP => features.sup,
                SUB => features.sub,
                SWAP if l.raw[m.outer.clone()].starts_with(':') => features.emoji,
                _ => true,
            }
    };
    let first = l.marks.partition_point(|m| m.outer.start < range.start);
    let mut marks = l.marks[first..]
        .iter()
        .take_while(|m| m.outer.start < range.end)
        .filter(valid)
        .peekable();
    if marks.peek().is_none() {
        return Projection::raw(&l.raw[range.clone()], range, 0);
    }
    let mut points = vec![range.start, range.end];
    let marks: Vec<_> = marks.collect();
    for m in &marks {
        points.extend([m.outer.start, m.inner.start, m.inner.end, m.outer.end])
    }
    points.sort_unstable();
    points.dedup();
    let mut current: Vec<&Decoration> = Vec::new();
    let mut idx = 0;
    let mut result = Projection {
        range,
        ..Default::default()
    };
    for pair in points.windows(2) {
        let src = pair[0]..pair[1];
        current.retain(|m| m.outer.end > src.start);
        while idx < marks.len() && marks[idx].outer.start <= src.start {
            current.push(marks[idx]);
            idx += 1
        }
        let mut flags = 0;
        let mut hidden = false;
        let mut value = &l.raw[src.clone()];
        for m in &current {
            let active = caret.is_some_and(|p| {
                let r = m.ranges(l).0;
                r.start <= p && p <= r.end
            });
            if m.flags & IMAGE != 0 && m.inner.is_empty() && !active && src.start == m.outer.start {
                // The placeholder can have the same UTF-8 length as an ASCII
                // fragment of a multiline tag. Always map it as one unit.
                if m.continuation.as_ref().is_some_and(|part| part.before > 0) {
                    hidden = true;
                }
                flags |= m.flags | SWAP;
                value = "\u{fffc}";
            } else if m.flags == BREAK {
                flags |= BREAK;
                if features.br || active {
                    flags |= SYNTAX
                } else {
                    value = &m.value
                }
            } else if m.flags == SMART {
                if !current
                    .iter()
                    .any(|d| d.flags & (INLINE_CODE | MATH | LINK | COMMENT) != 0)
                {
                    value = &m.value;
                    flags |= SWAP
                }
            } else if m.flags == SWAP {
                if !active {
                    if src.start == m.outer.start {
                        value = &m.value;
                        flags |= SWAP
                    } else {
                        hidden = true
                    }
                }
            } else if m.inner.contains(&src.start) {
                flags |= m.flags
            } else if active {
                flags |= SYNTAX
            } else {
                hidden = true
            }
        }
        if hidden || value.is_empty() {
            continue;
        }
        let begin = result.text.len();
        result.text.push_str(value);
        result.spans.push(Span {
            src,
            show: begin..result.text.len(),
            flags,
        });
    }
    result
}

/// Build a single flow for CommonMark soft line breaks without modifying the
/// document. A hard break keeps its own source range even when the marker is
/// hidden. The caller supplies an absolute caret across all continuation lines.
pub fn joined(lines: &[Line], caret: Option<usize>, features: Features) -> Projection {
    let base = lines[0].start;
    let mut out = Projection {
        range: 0..lines.last().unwrap().end() - base,
        ..Default::default()
    };
    for (i, l) in lines.iter().enumerate() {
        let shift = l.start - base;
        let next = i + 1 < lines.len();
        let slash = next
            && l.raw.ends_with('\\')
            && l.raw.bytes().rev().take_while(|&c| c == b'\\').count() % 2 == 1;
        let hard = next && (slash || l.raw.ends_with("  "));
        let end = l.raw.len() - usize::from(slash && caret != Some(l.end()));
        let p = project_at(l, caret, 0..end, features);
        let before = out.text.len();
        out.text.push_str(&p.text);
        out.spans.extend(p.spans.into_iter().map(|sp| Span {
            src: sp.src.start + shift..sp.src.end + shift,
            show: sp.show.start + before..sp.show.end + before,
            flags: sp.flags,
        }));
        if next {
            let start = out.text.len();
            out.text.push(if hard { '\u{200b}' } else { ' ' });
            out.spans.push(Span {
                show: start..out.text.len(),
                src: shift + end..shift + l.raw.len() + l.eol,
                flags: if hard { BREAK } else { SWAP },
            })
        }
    }
    out
}

pub fn bare_url(text: &str) -> &str {
    let mut url = text
        .split(|c: char| c.is_whitespace() || "<>，。！？、；」》\"'".contains(c))
        .next()
        .unwrap_or("")
        .trim_end_matches(['.', ',', ';', '!']);
    for (open, close) in [('(', ')'), ('[', ']'), ('（', '）')] {
        let trailing = url
            .matches(close)
            .count()
            .saturating_sub(url.matches(open).count());
        for _ in 0..trailing {
            if let Some(shorter) = url.strip_suffix(close) {
                url = shorter
            } else {
                break;
            }
        }
    }
    url
}

pub fn diagram_source<'a>(language: &str, text: &'a str) -> std::borrow::Cow<'a, str> {
    if language == "zenuml" && text.split_whitespace().next() != Some("zenuml") {
        format!("zenuml\n{text}").into()
    } else {
        text.into()
    }
}
