//! Full-width punctuation can delimit Markdown. Views and export use this
//! transient representation. Every range written to the document is in the
//! byte coordinates of the original source.
use super::{Index, Kind};
use std::{borrow::Cow, ops::Range};

pub struct Mapped<'a> {
    pub text: Cow<'a, str>,
    shifts: Vec<(usize, usize)>,
}
impl Mapped<'_> {
    pub fn source(&self, i: usize) -> usize {
        let n = self.shifts.partition_point(|&(end, _)| end <= i);
        if n == 0 {
            i
        } else {
            let (mapped, original) = self.shifts[n - 1];
            original + (i - mapped)
        }
    }
    pub fn range(&self, r: &mut Range<usize>) {
        *r = self.source(r.start)..self.source(r.end);
    }
}
fn candidate(s: &str) -> bool {
    (s.contains("](") && s.contains(' '))
        || s.contains([
            '【', '】', '［', '］', '（', '）', '！', '：', '〉', '》', '＞', '＃', '「', '『',
            '“', '‘',
        ])
}
pub fn map(s: &str, strict: bool) -> Mapped<'_> {
    map_rules(s, strict, true)
}
pub fn map_rules(s: &str, strict: bool, remap: bool) -> Mapped<'_> {
    let identity = Mapped {
        text: Cow::Borrowed(s),
        shifts: Vec::new(),
    };
    if strict || (!remap && !s.contains("](")) || !candidate(s) {
        return identity;
    }
    let mut edits = Vec::new();
    let t = s.trim_start();
    let indent = s.len() - t.len();
    for (pos, ch) in t.char_indices() {
        match ch {
            '〉' | '》' | '＞' => edits.push((indent + pos, '>')),
            '>' | ' ' | '\t' => (),
            _ => break,
        }
    }
    let hashes = t.chars().take_while(|c| matches!(c, '＃' | '#')).count();
    if (1..=6).contains(&hashes) && t.chars().nth(hashes).is_some() {
        for (pos, c) in t.char_indices().take(hashes) {
            if c == '＃' {
                edits.push((indent + pos, '#'))
            }
        }
    }
    let mut opens = Vec::new();
    let mut code = 0;
    let mut skip = 0;
    let mut expect_label = None;
    let mut dest: Option<(usize, usize)> = None;
    let mut tag = false;
    let mut quote = None;
    for (i, c) in s.char_indices() {
        if i < skip {
            continue;
        }
        let end = i + c.len_utf8();
        if c == '\\' {
            skip = end + s[end..].chars().next().map_or(0, char::len_utf8);
            continue;
        }
        if c == '`' {
            let n = s[i..].bytes().take_while(|&b| b == b'`').count();
            skip = i + n;
            if code == n {
                code = 0
            } else if code == 0 {
                code = n
            }
            continue;
        }
        if code != 0 {
            continue;
        }
        if let Some((opening, mut depth)) = dest {
            match c {
                '(' | '（' => depth += 1,
                ')' | '）' => depth -= 1,
                _ => (),
            }
            if depth == 0 {
                let begin = opening + s[opening..].chars().next().unwrap().len_utf8();
                let destination = s[begin..i].trim();
                // Keep a trailing title separate. Angle-bracket URLs already support spaces.
                if !destination.starts_with('<') && !destination.contains(['\r', '\n']) {
                    let mut url = destination;
                    for (a, b) in [('"', '"'), ('\'', '\''), ('(', ')')] {
                        if let Some(body) = destination.strip_suffix(b)
                            && let Some((before, _)) = body.rsplit_once(a)
                            && before.ends_with(char::is_whitespace)
                        {
                            url = before.trim_end();
                            break;
                        }
                    }
                    let offset = begin + s[begin..i].len() - s[begin..i].trim_start().len();
                    for (n, _) in url.match_indices(' ') {
                        edits.push((offset + n, ' '));
                    }
                }
                edits.push((opening, '('));
                edits.push((i, ')'));
                dest = None
            } else {
                dest = Some((opening, depth))
            }
            continue;
        }
        if c == '<' && s[end..].starts_with(|c: char| c.is_ascii_alphabetic()) {
            tag = true
        }
        if tag {
            if let Some((begin, close)) = quote {
                if c == close {
                    edits.push((begin, '"'));
                    edits.push((i, '"'));
                    quote = None
                }
            } else if c == '>' {
                tag = false
            } else if matches!(c, '「' | '『' | '“' | '‘') && s[..i].trim_end().ends_with('=')
            {
                quote = Some((
                    i,
                    match c {
                        '「' => '」',
                        '『' => '』',
                        '“' => '”',
                        _ => '’',
                    },
                ));
            }
            continue;
        }
        if matches!(c, '[' | '【' | '［') {
            opens.push((i, end));
            continue;
        }
        if !matches!(c, ']' | '】' | '］') {
            continue;
        }
        let Some((begin, inner)) = opens.pop() else {
            continue;
        };
        let next = s[end..].chars().next();
        let task = matches!(&s[inner..i], "x" | "X" | " ")
            && next.is_some_and(char::is_whitespace)
            && s[..begin].trim_end().ends_with(['-', '*', '+', '.', ')']);
        let label = &s[inner..i];
        let reference = begin == indent && matches!(next, Some(':' | '：'));
        let paired = matches!(next, Some('[' | '【' | '［'));
        let link = matches!(next, Some('(' | '（'));
        if task
            || reference
            || paired
            || link
            || expect_label == Some(begin)
            || label.starts_with('^')
            || label.eq_ignore_ascii_case("toc")
        {
            edits.push((begin, '['));
            edits.push((i, ']'));
            if s[..begin].ends_with('！') {
                edits.push((begin - '！'.len_utf8(), '!'))
            }
            if reference {
                edits.push((end, ':'))
            }
            if paired {
                expect_label = Some(end)
            }
            if link {
                dest = Some((end, 1));
                skip = end + next.unwrap().len_utf8()
            }
        }
    }
    if edits.is_empty() {
        return identity;
    }
    edits.sort_unstable();
    let mut text = String::with_capacity(s.len());
    let mut last = 0;
    let mut shifts = Vec::new();
    for (i, replacement) in edits {
        if i < last || (replacement != ' ' && (!remap || s[i..].starts_with(replacement))) {
            continue;
        }
        text.push_str(&s[last..i]);
        if replacement == ' ' {
            shifts.push((text.len() + 1, i));
            shifts.push((text.len() + 2, i));
            text.push_str("%20");
        } else {
            text.push(replacement);
        }
        last = i + s[i..].chars().next().unwrap().len_utf8();
        shifts.push((text.len(), last))
    }
    if shifts.is_empty() {
        return identity;
    }
    text.push_str(&s[last..]);
    Mapped {
        text: text.into(),
        shifts,
    }
}

pub fn document(s: &str, strict: bool) -> Cow<'_, str> {
    document_with_rules(s, strict, true)
}
pub fn document_with_rules(s: &str, strict: bool, remap: bool) -> Cow<'_, str> {
    if strict
        || (!candidate(s)
            && !s.contains('#')
            && !s.contains("\n  ")
            && !s.contains("\n>")
            && !s.contains("\n\t"))
    {
        return s.into();
    }
    let mut data = String::with_capacity(s.len());
    let mut numbering = super::lists::Sequences::default();
    for row in Index::with_options(s, strict, remap).lines {
        let marker = numbering.advance(&row);
        if row.kind.fenced()
            && !matches!(row.kind, Kind::HtmlStart | Kind::HtmlBody | Kind::HtmlEnd)
        {
            data.push_str(&row.raw)
        } else {
            let mapped = map_rules(&row.raw, false, remap);
            if marker.extra > 0 {
                let text = &mapped.text;
                let quote = super::lists::quote_end(
                    &text[..text.len() - text.trim_start_matches([' ', '>', '\t']).len()],
                );
                data.push_str(&text[..quote]);
                data.push_str(&" ".repeat(marker.extra));
                data.push_str(&text[quote..]);
            } else if matches!(row.kind, Kind::Heading(_))
                && row.prefix > 0
                && row.raw[..row.prefix].ends_with(['#', '＃'])
            {
                // pulldown-cmark requires the space; only the transient export
                // input needs it. Preserve compact markers in the real file.
                let text = &mapped.text;
                let pos = text.len() - text.trim_start().trim_start_matches('#').len();
                data.push_str(&text[..pos]);
                data.push(' ');
                data.push_str(&text[pos..]);
            } else {
                data.push_str(&mapped.text)
            }
        }
        data.push_str(&s[row.end()..row.end() + row.eol])
    }
    data.into()
}

pub fn is_smart(raw: &str, display: &str, quotes: bool, dashes: bool) -> bool {
    quotes && matches!((raw, display), ("'", "‘" | "’") | ("\"", "“" | "”"))
        || dashes && matches!((raw, display), ("--", "–") | ("---", "—") | ("...", "…"))
}
pub fn smart_export(s: &str, quotes: bool, dashes: bool) -> Cow<'_, str> {
    if !quotes && !dashes {
        return s.into();
    }
    use pulldown_cmark::{Event, Options, Parser};
    let mut start = 0;
    let mut output = String::new();
    let opts = super::options() | Options::ENABLE_SMART_PUNCTUATION;
    for (e, r) in Parser::new_ext(s, opts).into_offset_iter() {
        if let Event::Text(value) = e
            && r.start >= start
            && is_smart(&s[r.clone()], &value, quotes, dashes)
        {
            let before = s[..r.start]
                .rsplit(char::is_whitespace)
                .next()
                .unwrap_or("");
            if before.contains("http://")
                || before.contains("https://")
                || before.starts_with("www.")
            {
                continue;
            }
            output.push_str(&s[start..r.start]);
            output.push_str(&value);
            start = r.end
        }
    }
    if start == 0 {
        return s.into();
    }
    output.push_str(&s[start..]);
    output.into()
}
