//! The renderer can use several independent WebKit jobs. Resolve numbering
//! and references in source order first, so the order of completion does not
//! affect what is shown. Only the temporary TeX passed to MathJax changes.
use super::{COMMENT, Decoration, INLINE_CODE, Index, Kind, LINK, MATH};
use std::{borrow::Cow, collections::HashMap, ops::Range};

pub const LEGACY: u32 = 1 << 20;
pub(super) fn escaped_at(s: &str, i: usize) -> bool {
    s[..i].bytes().rev().take_while(|&c| c == b'\\').count() % 2 == 1
}

/// Only look for delimiters outside existing literal ranges, and never pair
/// across physical lines. Leaving the parser's range intact protects escaped
/// parentheses inside code, comments and link targets.
pub(super) fn inline_latex(s: &str) -> Vec<Range<usize>> {
    use pulldown_cmark::{Event, Parser, Tag};
    if !s.contains(r"\(") || !s.contains(r"\)") {
        return Vec::new();
    }
    let mut protected = Vec::new();
    for (event, range) in Parser::new_ext(s, super::options()).into_offset_iter() {
        if matches!(
            event,
            Event::Code(_)
                | Event::InlineMath(_)
                | Event::DisplayMath(_)
                | Event::InlineHtml(_)
                | Event::Html(_)
                | Event::Start(
                    Tag::CodeBlock(_) | Tag::Link { .. } | Tag::Image { .. } | Tag::HtmlBlock
                )
        ) {
            protected.push(range)
        }
    }
    let mut blocked = protected.into_iter().peekable();
    let mut open = None;
    let mut ranges = Vec::new();
    for (i, ch) in s.match_indices(['\\', '\n', '\r']) {
        if ch != "\\" {
            open = None;
            continue;
        }
        while blocked.peek().is_some_and(|r| r.end <= i) {
            blocked.next();
        }
        if blocked.peek().is_some_and(|r| r.contains(&i)) || escaped_at(s, i) {
            continue;
        }
        match s.as_bytes().get(i + 1) {
            Some(b'(') => open = Some(i),
            Some(b')') => {
                if let Some(start) = open.take()
                    && !s[start + 2..i].trim().is_empty()
                {
                    ranges.push(start..i + 2)
                }
            }
            _ => {}
        }
    }
    ranges
}

/// A temporary form for pulldown-cmark. Never reinterpret a literal dollar,
/// a subscript or smart punctuation inside a delimited inline equation.
pub(crate) fn export_latex<'a>(
    s: &'a str,
    p: &crate::settings::Prefs,
) -> (Cow<'a, str>, HashMap<String, String>) {
    let mut aliases = HashMap::new();
    if !p.on("latexDelimiters") || !(s.contains(r"\[") || s.contains(r"\(")) {
        return (s.into(), aliases);
    }
    let mut stem = "MTexpr".to_owned();
    while s.contains(&stem) {
        stem.push('M');
    }
    let mut data = String::with_capacity(s.len());
    let mut last = 0;
    let mut start = None;
    let doc = Index::with_extensions(s, p.on("strict"), p.on("remap"), p.extensions());
    let mut put = |range: Range<usize>, value: &str| {
        data.push_str(&s[last..range.start]);
        data.push_str(value);
        last = range.end;
    };
    for line in &doc.lines {
        let text = line.raw.trim();
        let offset = line.start + line.raw.len() - line.raw.trim_start().len();
        match line.kind {
            Kind::MathStart if text == r"\[" => start = Some(offset),
            Kind::MathEnd if text == r"\]" => {
                if let Some(first) = start.take() {
                    let key = format!("{stem}{}", aliases.len());
                    put(first..offset + 2, &format!("$${key}$$"));
                    aliases.insert(
                        key,
                        s[first + 2..line.start]
                            .trim_matches(['\r', '\n'])
                            .replace("\r\n", "\n"),
                    );
                }
            }
            Kind::MathSingle if text.starts_with(r"\[") => {
                let key = format!("{stem}{}", aliases.len());
                put(offset..offset + text.len(), &format!("$${key}$$"));
                aliases.insert(key, text[2..text.len() - 2].to_owned());
            }
            _ if p.on("math") => {
                for m in &line.marks {
                    if m.flags == MATH && line.raw[m.outer.clone()].starts_with(r"\(") {
                        let key = format!("{stem}{}", aliases.len());
                        put(m.ranges(line).0, &format!("${key}$"));
                        aliases.insert(key, m.value.clone());
                    }
                }
            }
            _ => {}
        }
    }
    if last == 0 {
        return (s.into(), aliases);
    }
    data.push_str(&s[last..]);
    (data.into(), aliases)
}
pub fn legacy_ranges(s: &str, marks: &[Decoration]) -> Vec<Range<usize>> {
    let mut ranges = Vec::new();
    let mut start = None;
    for (i, _) in s.match_indices('$') {
        if s[..i].ends_with('$')
            || s[i + 1..].starts_with('$')
            || s[..i].bytes().rev().take_while(|&c| c == b'\\').count() % 2 == 1
        {
            continue;
        }
        if marks
            .iter()
            .any(|m| m.flags & (MATH | INLINE_CODE | LINK | COMMENT) != 0 && m.outer.contains(&i))
        {
            start = None;
            continue;
        }
        if let Some(begin) = start.take() {
            let inner = &s[begin + 1..i];
            if !inner.trim().is_empty() && !inner.contains(['\r', '\n']) {
                ranges.push(begin..i + 1)
            }
        } else {
            start = Some(i)
        }
    }
    ranges
}
pub fn legacy_export(s: &str, enabled: bool) -> Cow<'_, str> {
    if !enabled || !s.contains('$') {
        return s.into();
    }
    let mut answer = String::new();
    let mut start = 0;
    for row in Index::new(s).lines {
        for m in row.marks.iter().filter(|m| m.flags & LEGACY != 0) {
            let (r, v) = m.ranges(&row);
            if start > r.start {
                continue;
            }
            answer.push_str(&s[start..r.start]);
            answer.push('$');
            answer.push_str(s[v].trim());
            answer.push('$');
            start = r.end
        }
    }
    if start == 0 {
        return s.into();
    }
    answer.push_str(&s[start..]);
    answer.into()
}
#[derive(Default)]
pub struct Equations {
    blocks: Vec<(usize, String)>,
    labels: HashMap<String, String>,
    definitions: String,
    // End of the document macro preamble after each defining block.
    versions: Vec<(usize, usize)>,
}
#[derive(Default)]
struct Numbering {
    next: usize,
    labels: HashMap<String, String>,
}
fn command<'a>(s: &'a str, name: &str) -> Option<(Range<usize>, &'a str)> {
    let start = s.find(name)?;
    let mut level = 1;
    let from = start + name.len();
    for (i, c) in s[from..].char_indices() {
        if c == '{' {
            level += 1
        }
        if c == '}' {
            level -= 1
        }
        if level == 0 {
            return Some((start..from + i + 1, &s[from..from + i]));
        }
    }
    None
}
impl Numbering {
    fn row(&mut self, s: &str, automatic: bool) -> String {
        let explicit = command(s, "\\tag{")
            .or_else(|| command(s, "\\tag*{"))
            .map(|(_, v)| v.to_owned());
        let auto = automatic
            && explicit.is_none()
            && !s.trim().is_empty()
            && !s.contains("\\notag")
            && !s.contains("\\nonumber");
        let value = if auto {
            self.next += 1;
            Some(self.next.to_string())
        } else {
            explicit
        };
        let mut result = s.to_owned();
        while let Some((range, key)) = command(&result, "\\label{") {
            if let Some(number) = &value {
                self.labels
                    .entry(key.to_string())
                    .or_insert_with(|| number.clone());
            }
            result.replace_range(range, "");
        }
        if auto {
            result.push_str(&format!("\n\\tag{{{}}}", self.next))
        }
        result
    }
    fn display(&mut self, source: &str, mode: &str, wrap: bool) -> String {
        let s = source.trim();
        if let Some((r, env)) = command(s, "\\begin{")
            && r.start == 0
            && matches!(
                env.trim_end_matches('*'),
                "equation" | "align" | "gather" | "alignat" | "flalign" | "eqnarray" | "multline"
            )
            && let Some(end) = s.rfind(&format!("\\end{{{env}}}"))
            && end >= r.end
        {
            let auto = mode != "None" && !env.ends_with('*');
            let body = &s[r.end..end];
            let mut result = s[..r.end].to_string();
            if matches!(env.trim_end_matches('*'), "equation" | "multline") {
                result.push_str(&self.row(body, auto))
            } else {
                let mut last = 0;
                let mut depth = 0;
                for (pos, _) in body.match_indices("\\\\") {
                    let part = &body[last..pos];
                    depth += part.matches("\\begin{").count();
                    depth = depth.saturating_sub(part.matches("\\end{").count());
                    if depth == 0 {
                        result.push_str(&self.row(part, auto));
                        result.push_str("\\\\");
                    } else {
                        result.push_str(part);
                        result.push_str("\\\\")
                    }
                    last = pos + 2;
                }
                result.push_str(&self.row(&body[last..], auto));
            }
            result.push_str(&s[end..]);
            return result;
        }
        if wrap
            && (s.contains("\\\\") || s.contains("\\newline"))
            && !s.contains("\\begin{")
            && !s.contains("\\displaylines")
        {
            return self.row(&format!("\\displaylines{{{s}}}"), mode == "All");
        }
        self.row(s, mode == "All")
    }
}
// TeX definitions at the start of display blocks are available to later
// expressions in this document. Never share a live macro namespace between
// surfaces. Incomplete definitions stay in the edited block for diagnostics.
fn argument(s: &str, open: u8, close: u8) -> Option<&str> {
    if s.as_bytes().first() != Some(&open) {
        return None;
    }
    let mut level = 0;
    let mut escape = false;
    let mut comment = false;
    for (i, &c) in s.as_bytes().iter().enumerate() {
        if comment {
            comment = c != b'\n';
            continue;
        }
        if escape {
            escape = false;
            continue;
        }
        match c {
            b'%' => comment = true,
            b'\\' => escape = true,
            _ if c == open => level += 1,
            _ if c == close => {
                level -= 1;
                if level == 0 {
                    return Some(&s[i + 1..]);
                }
            }
            _ => (),
        }
    }
    None
}
fn definition(s: &str) -> Option<&str> {
    let rest = s.strip_prefix('\\')?;
    let after = rest.trim_start_matches(|ch: char| ch.is_ascii_alphabetic());
    let name = &rest[..rest.len() - after.len()];
    let mut value = after.strip_prefix('*').unwrap_or(after).trim_start();
    match name {
        "def" | "gdef" => {
            value = value.strip_prefix('\\')?;
            value = &value[value.find('{')?..];
        }
        "newcommand"
        | "renewcommand"
        | "providecommand"
        | "DeclareMathOperator"
        | "newenvironment"
        | "renewenvironment" => {
            if value.starts_with('{') {
                value = argument(value, b'{', b'}')?;
            } else {
                value = value.strip_prefix('\\')?;
                let next = value.trim_start_matches(|c: char| c.is_ascii_alphabetic());
                if next.len() == value.len() {
                    return None;
                }
                value = next;
            }
            while value.trim_start().starts_with('[') {
                value = argument(value.trim_start(), b'[', b']')?
            }
        }
        _ => return None,
    }
    value = argument(value.trim_start(), b'{', b'}')?;
    if name.ends_with("environment") {
        value = argument(value.trim_start(), b'{', b'}')?
    }
    Some(value)
}
fn preamble(block: &str) -> (&str, &str) {
    let mut tail = block;
    let mut end = 0;
    loop {
        tail = tail.trim_start();
        if tail.starts_with('%') {
            tail = tail.split_once('\n').map_or("", |(_, v)| v);
            continue;
        }
        let Some(next) = definition(tail) else { break };
        end = block.len() - next.len();
        tail = next;
    }
    (&block[..end], &block[end..])
}

impl Equations {
    pub fn collect(index: &Index, mode: &str, wrap: bool) -> Self {
        Self::collect_export(index, mode, wrap, &HashMap::new())
    }
    pub(crate) fn collect_export(
        index: &Index,
        mode: &str,
        wrap: bool,
        aliases: &HashMap<String, String>,
    ) -> Self {
        let mut state = Numbering::default();
        let mut blocks = Vec::new();
        let mut definitions = String::new();
        let mut versions = Vec::new();
        for (n, line) in index.lines.iter().enumerate() {
            let source = match &line.kind {
                Kind::MathSingle => line.raw.trim()[2..line.raw.trim().len() - 2].to_owned(),
                Kind::MathStart | Kind::FenceStart(_)
                    if line.kind == Kind::MathStart
                        || index.extensions.code_math
                            && matches!(&line.kind,Kind::FenceStart(lang)if matches!(lang.as_str(),"latex-math"|"math")) =>
                {
                    let group = index.group(n);
                    let end = group.end
                        - usize::from(matches!(
                            index.lines[group.end - 1].kind,
                            Kind::MathEnd | Kind::FenceEnd
                        ));
                    index.lines[n + 1..end]
                        .iter()
                        .map(|l| l.raw.as_str())
                        .collect::<Vec<_>>()
                        .join("\n")
                }
                _ => continue,
            };
            let raw = aliases.get(&source).unwrap_or(&source);
            let (macros, expression) = preamble(raw);
            if !macros.is_empty() {
                if definitions.len() + macros.len() < 24000 {
                    definitions.push_str(macros);
                    definitions.push('\n');
                    versions.push((n, definitions.len()));
                }
                blocks.push((
                    n,
                    format!("{macros}\n{}", state.display(expression, mode, wrap)),
                ));
            } else {
                blocks.push((n, state.display(raw, mode, wrap)));
            }
        }
        Self {
            blocks,
            labels: state.labels,
            definitions,
            versions,
        }
    }
    pub fn resolve<'a>(&self, input: &'a str) -> Cow<'a, str> {
        if self.labels.is_empty() || !input.contains("ref{") {
            return input.into();
        }
        let mut answer = String::new();
        let mut start = 0;
        for (i, _) in input.match_indices('\\') {
            if i < start {
                continue;
            }
            let tail = &input[i..];
            let wrapped = tail.starts_with("\\eqref{");
            if !wrapped && !tail.starts_with("\\ref{") {
                continue;
            }
            let from = if wrapped { 7 } else { 5 };
            if let Some((key, _)) = tail[from..].split_once('}')
                && let Some(label) = self.labels.get(key)
            {
                answer.push_str(&input[start..i]);
                if wrapped {
                    answer.push('(')
                }
                answer.push_str(label);
                if wrapped {
                    answer.push(')')
                }
                start = i + from + key.len() + 1
            }
        }
        answer.push_str(&input[start..]);
        answer.into()
    }
    pub fn inline<'a>(&self, n: usize, input: &'a str) -> Cow<'a, str> {
        let value = self.resolve(input);
        if !input.contains('\\') || self.versions.is_empty() {
            return value;
        }
        let previous = self.versions.partition_point(|&(line, _)| line < n);
        if previous == 0 {
            return value;
        }
        let end = self.versions[previous - 1].1;
        let mut full = String::with_capacity(end + value.len());
        full.push_str(&self.definitions[..end]);
        full.push_str(&value);
        Cow::Owned(full)
    }
    pub fn block<'a>(&'a self, n: usize, fallback: &'a str) -> Cow<'a, str> {
        let raw = self
            .blocks
            .binary_search_by_key(&n, |(line, _)| *line)
            .map_or(fallback, |idx| self.blocks[idx].1.as_str());
        self.inline(n, raw)
    }
}
