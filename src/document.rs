mod clear;
mod counts;
pub use counts::{Counts, WordCounter};
mod headings;
mod inline;
mod lists;
use crate::markdown::Index;
pub use lists::ListStyle;
use ropey::Rope;
use std::{
    ops::Range,
    time::{Duration, Instant},
};
use unicode_segmentation::UnicodeSegmentation;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    pub anchor: usize,
    pub head: usize,
}
impl Selection {
    pub fn caret(p: usize) -> Self {
        Self { anchor: p, head: p }
    }
    pub fn range(self) -> Range<usize> {
        self.anchor.min(self.head)..self.head.max(self.anchor)
    }
    pub fn empty(self) -> bool {
        self.anchor == self.head
    }
}
impl From<Range<usize>> for Selection {
    fn from(r: Range<usize>) -> Self {
        Self {
            anchor: r.start,
            head: r.end,
        }
    }
}
#[derive(Clone)]
struct State {
    text: Rope,
    eol: &'static str,
    sel: Selection,
    version: u64,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Change {
    Typing,
    Erase,
    Atomic,
    Composition,
}

pub struct Document {
    text: Rope,
    pub sel: Selection,
    /// A soft line break has two caret positions at the same byte offset.
    pub(crate) upstream: bool,
    /// A GFM body row may omit its trailing cells. Do not change source on navigation.
    pub(crate) missing_cell: Option<usize>,
    pub marked: Option<Range<usize>>,
    pub index: Index,
    undo: Vec<State>,
    redo: Vec<State>,
    next: u64,
    version: u64,
    saved: u64,
    pub revision: u64,
    last: Option<(Change, usize, Instant)>,
    pub eol: &'static str,
    pub bom: bool,
    pub readonly: bool,
    pub last_edit: Instant,
}
impl Document {
    pub fn new(s: &str) -> Self {
        let bom = s.starts_with('\u{FEFF}');
        let s = s.strip_prefix('\u{FEFF}').unwrap_or(s);
        let eol = if s.split_once('\n').is_some_and(|(a, _)| a.ends_with('\r')) {
            "\r\n"
        } else {
            "\n"
        };
        let text = Rope::from_str(s);
        Self {
            text,
            sel: Selection::default(),
            upstream: false,
            missing_cell: None,
            marked: None,
            index: Index::new(s),
            undo: vec![],
            redo: vec![],
            next: 0,
            version: 0,
            saved: 0,
            revision: 0,
            last: None,
            eol,
            bom,
            readonly: false,
            last_edit: Instant::now(),
        }
    }
    /// Keep the exact in-memory source and its index, without editing history or caret.
    pub(crate) fn read_only_snapshot(&self) -> Self {
        Self {
            text: self.text.clone(),
            index: self.index.clone(),
            eol: self.eol,
            bom: self.bom,
            readonly: true,
            ..Self::new("")
        }
    }
    pub fn len(&self) -> usize {
        self.text.len_bytes()
    }
    pub fn is_empty(&self) -> bool {
        self.text.len_bytes() == 0
    }
    pub fn lines(&self) -> usize {
        self.index.lines.len()
    }
    pub fn line(&self, p: usize) -> usize {
        self.index.line_at(p.min(self.len()))
    }
    pub fn line_bounds(&self, n: usize) -> Range<usize> {
        let row = &self.index.lines[n.min(self.lines() - 1)];
        row.start..row.end()
    }
    pub fn current(&self) -> Range<usize> {
        self.line_bounds(self.line(self.sel.head))
    }
    pub fn selected_lines(&self) -> Range<usize> {
        let r = self.sel.range();
        self.line_bounds(self.line(r.start)).start
            ..self
                .line_bounds(self.line(if r.is_empty() { r.end } else { r.end - 1 }))
                .end
    }
    pub fn cursor(&self) -> usize {
        self.sel.head
    }
    /// The first editable character of a styled block follows its marker.
    pub fn content_position(&self, p: usize) -> usize {
        use crate::markdown::Kind;
        let l = &self.index.lines[self.line(p)];
        match l.kind {
            Kind::Heading(_) | Kind::Quote | Kind::Alert(_) | Kind::Item => {
                p.max(l.start + l.prefix)
            }
            Kind::Meta
                if p == 0
                    && self
                        .index
                        .lines
                        .get(2)
                        .is_some_and(|l| l.kind == Kind::Meta) =>
            {
                self.index.lines[1].start
            }
            Kind::Table | Kind::Delimiter => {
                crate::table::Table::cell(self, p).map_or(p, |r| p.clamp(r.start, r.end))
            }
            _ => p,
        }
    }
    pub fn remove_prefix(&mut self) -> bool {
        if self.readonly || !self.sel.empty() {
            return false;
        }
        let start = self.current().start;
        let first = self.content_position(start);
        if self.cursor() == first
            && matches!(
                self.index.lines[self.line(start)].kind,
                crate::markdown::Kind::Heading(_)
            )
        {
            self.heading(|_| 0);
            return true;
        }
        if first == start
            || self.cursor() != first
            || self.index.lines[self.line(start)].kind.table()
        {
            return false;
        }
        let line = &self.index.lines[self.line(first)];
        let last = if let Some(marker) = line.list().and_then(|p| p.marker) {
            marker
        } else if matches!(
            line.kind,
            crate::markdown::Kind::Quote | crate::markdown::Kind::Alert(_)
        ) {
            line.raw[..line.prefix]
                .rfind(['>', '》', '〉', '＞'])
                .unwrap_or(0)
        } else {
            line.raw.len() - line.raw.trim_start().len()
        };
        self.replace(start + last..first, "");
        true
    }
    pub fn strict_markdown(&mut self, strict: bool) {
        self.markdown_options(strict, self.index.remap)
    }
    pub fn markdown_options(&mut self, strict: bool, remap: bool) {
        self.parser_options(strict, remap, self.index.extensions)
    }
    pub fn apply_markdown(&mut self, prefs: &crate::settings::Prefs) {
        self.parser_options(prefs.on("strict"), prefs.on("remap"), prefs.extensions())
    }
    fn parser_options(
        &mut self,
        strict: bool,
        remap: bool,
        extensions: crate::markdown::Extensions,
    ) {
        if self.index.strict != strict
            || self.index.remap != remap
            || self.index.extensions != extensions
        {
            self.index = Index::with_extensions(&self.source(), strict, remap, extensions)
        }
    }
    pub fn dirty(&self) -> bool {
        self.version != self.saved
    }
    pub fn unsaved(&mut self) {
        self.saved = u64::MAX;
    }
    pub fn did_save(&mut self) {
        self.saved = self.version;
        self.last = None
    }
    /// A background folder scan can share unedited Rope chunks with the UI.
    pub(crate) fn snapshot(&self) -> Rope {
        self.text.clone()
    }
    pub fn source(&self) -> String {
        self.text.to_string()
    }
    pub fn disk_text(&self) -> String {
        let mut s = self.source();
        if self.bom {
            s.insert(0, '\u{FEFF}')
        }
        s
    }
    pub fn slice(&self, r: Range<usize>) -> String {
        self.text.byte_slice(self.safe(r)).to_string()
    }
    pub fn selected(&self) -> String {
        self.slice(self.sel.range())
    }
    pub fn safe(&self, r: Range<usize>) -> Range<usize> {
        self.bound(r.start)..self.bound(r.end.max(r.start))
    }
    pub fn bound(&self, p: usize) -> usize {
        self.text
            .char_to_byte(self.text.byte_to_char(p.min(self.len())))
    }
    pub fn to_utf16(&self, p: usize) -> usize {
        self.text
            .char_to_utf16_cu(self.text.byte_to_char(p.min(self.len())))
    }
    pub fn from_utf16(&self, u: usize) -> usize {
        self.text
            .char_to_byte(self.text.utf16_cu_to_char(u.min(self.text.len_utf16_cu())))
    }
    pub fn utf16_range(&self, r: Range<usize>) -> Range<usize> {
        self.to_utf16(r.start)..self.to_utf16(r.end)
    }
    pub fn byte_range(&self, r: Range<usize>) -> Range<usize> {
        self.from_utf16(r.start)..self.from_utf16(r.end)
    }
    pub fn select(&mut self, sel: impl Into<Selection>) {
        self.upstream = false;
        self.missing_cell = None;
        let s = sel.into();
        self.sel = Selection {
            anchor: self.bound(s.anchor),
            head: self.bound(s.head),
        };
        self.unmark();
        self.last = None;
    }
    pub fn to(&mut self, p: usize, extend: bool) {
        self.select(Selection {
            anchor: if extend { self.sel.anchor } else { p },
            head: p,
        });
    }
    pub fn unmark(&mut self) {
        if self.marked.take().is_some() {
            self.last = None
        }
    }
    pub fn word(&self, p: usize) -> Range<usize> {
        let r = self.line_bounds(self.line(p));
        let s = self.slice(r.clone());
        let col = p.saturating_sub(r.start);
        for (i, word) in s.split_word_bound_indices() {
            if i + word.len() > col || i + word.len() == s.len() {
                return r.start + i..r.start + i + word.len();
            }
        }
        r
    }
    pub fn step(&self, p: usize, right: bool, word: bool) -> usize {
        let p = self.bound(p);
        let n = self.line(p);
        let line = &self.index.lines[n];
        let col = p - line.start;
        if right {
            if col >= line.raw.len() {
                return self.index.lines.get(n + 1).map_or(self.len(), |l| l.start);
            }
            let s = &line.raw[col..];
            if word {
                return s
                    .unicode_word_indices()
                    .next()
                    .map_or(line.end(), |(i, w)| p + i + w.len());
            }
            p + s.graphemes(true).next().map_or(0, str::len)
        } else {
            if col == 0 {
                return if n > 0 {
                    self.index.lines[n - 1].end()
                } else {
                    0
                };
            }
            if col > line.raw.len() {
                return line.end();
            }
            let s = &line.raw[..col];
            if word {
                return s
                    .unicode_word_indices()
                    .next_back()
                    .map_or(line.start, |(i, _)| line.start + i);
            }
            p - s.graphemes(true).next_back().map_or(0, str::len)
        }
    }
    fn state(&self) -> State {
        State {
            text: self.text.clone(),
            eol: self.eol,
            sel: self.sel,
            version: self.version,
        }
    }
    fn edit(&mut self, range: Range<usize>, new: &str, kind: Change) -> bool {
        if self.readonly {
            return false;
        }
        self.upstream = false;
        let r = self.safe(range);
        let missing = if self.missing_cell.is_some() && self.sel.empty() && r == self.sel.range() {
            crate::table::Table::fill_missing(self, new)
        } else {
            None
        };
        self.missing_cell = None;
        let new = missing.as_ref().map_or(new, |(text, _)| text.as_str());
        let merging = self.last.is_some_and(|(k, p, t)| {
            k == kind
                && (kind == Change::Composition && self.marked.is_some()
                    || (kind != Change::Atomic
                        && self.sel.empty()
                        && p == self.cursor()
                        && t.elapsed() < Duration::from_millis(750)
                        && ((kind == Change::Typing && r.start == p && r.is_empty())
                            || (kind == Change::Erase && (r.end == p || r.start == p)))))
        });
        if self.text.byte_slice(r.clone()) == new {
            self.sel = Selection::caret(r.start + new.len());
            self.marked = None;
            return false;
        }
        if !merging {
            self.undo.push(self.state());
            if self.undo.len() > 600 {
                self.undo.remove(0);
            }
        }
        self.redo.clear();
        let start = self.text.byte_to_char(r.start);
        self.text.remove(start..self.text.byte_to_char(r.end));
        if !new.is_empty() {
            self.text.insert(start, new);
        }
        self.index.changed(&self.text, r.clone(), new.len());
        self.sel = Selection::caret(
            missing
                .as_ref()
                .map_or(r.start + new.len(), |(_, caret)| *caret),
        );
        self.marked = None;
        self.next += 1;
        self.version = self.next;
        self.revision += 1;
        self.last_edit = Instant::now();
        self.last = Some((kind, self.cursor(), self.last_edit));
        true
    }
    pub fn replace(&mut self, r: Range<usize>, s: &str) {
        self.edit(r, s, Change::Atomic);
    }
    /// Apply link destinations in source coordinates as one undo step. Only
    /// touch the span between the first and last changed destinations. Keep
    /// each selection edge attached to its original side of the replacement.
    pub(crate) fn rewrite_destinations(&mut self, mut edits: Vec<(Range<usize>, String)>) -> bool {
        if self.readonly || self.marked.is_some() {
            return false;
        }
        edits.sort_by_key(|(r, _)| (r.start, r.end));
        edits.dedup();
        let mut at = 0;
        for (range, _) in &edits {
            if range.start < at || self.safe(range.clone()) != *range {
                return false;
            }
            at = range.end;
        }
        edits.retain(|(r, text)| self.text.byte_slice(r.clone()) != text.as_str());
        let (Some((first, _)), Some((last, _))) = (edits.first(), edits.last()) else {
            return false;
        };
        let span = first.start..last.end;
        let mut result = String::with_capacity(span.len());
        let mut offset = span.start;
        for (range, text) in &edits {
            for chunk in self.text.byte_slice(offset..range.start).chunks() {
                result.push_str(chunk)
            }
            result.push_str(text);
            offset = range.end;
        }
        let remap = |p: usize, leading: bool| {
            let mut shift = 0isize;
            for (range, text) in &edits {
                if p < range.start || (p == range.start && !range.is_empty()) {
                    break;
                }
                if p < range.end {
                    return range.start.saturating_add_signed(shift)
                        + if leading { 0 } else { text.len() };
                }
                shift += text.len() as isize - range.len() as isize;
            }
            p.saturating_add_signed(shift)
        };
        let Selection { anchor, head } = self.sel;
        let sel = Selection {
            anchor: remap(anchor, anchor < head),
            head: remap(head, head < anchor),
        };
        self.replace(span, &result);
        self.select(sel);
        true
    }
    /// Reorder the affected span in one history step. The source outside it
    /// retains its original byte representation, including mixed newlines.
    pub fn drop_selection(&mut self, target: usize, copy: bool) -> bool {
        let target = self.bound(target);
        let r = self.sel.range();
        if self.readonly
            || self.marked.is_some()
            || r.is_empty()
            || (r.start..=r.end).contains(&target)
        {
            return false;
        }
        let selected = self.slice(r.clone());
        let start = if copy {
            self.replace(target..target, &selected);
            target
        } else if target < r.start {
            let mut span = selected;
            span.push_str(&self.slice(target..r.start));
            self.replace(target..r.end, &span);
            target
        } else {
            let mut span = self.slice(r.end..target);
            span.push_str(&selected);
            self.replace(r.start..target, &span);
            target - r.len()
        };
        self.select(start..start + r.len());
        true
    }
    pub fn insert(&mut self, s: &str) {
        self.replace(self.sel.range(), s)
    }
    pub fn input(&mut self, r: Option<Range<usize>>, s: &str) {
        let kind = if self.marked.is_some() {
            Change::Composition
        } else if s.contains(['\n', '\r']) || s.chars().count() > 1 {
            Change::Atomic
        } else {
            Change::Typing
        };
        self.edit(
            r.or(self.marked.clone())
                .unwrap_or_else(|| self.sel.range()),
            s,
            kind,
        );
    }
    pub fn compose(&mut self, r: Option<Range<usize>>, s: &str, selected: Option<Range<usize>>) {
        if self.readonly {
            return;
        }
        let r = self.safe(
            r.or(self.marked.clone())
                .unwrap_or_else(|| self.sel.range()),
        );
        self.compose_with_suffix(r, s, s.len(), selected)
    }
    /// Only the leading text is managed by the IME. On initial input a
    /// cross-cell edit must keep the intervening table markup in the same
    /// history step, but outside the next marked-text replacement.
    pub(crate) fn compose_with_suffix(
        &mut self,
        r: Range<usize>,
        replacement: &str,
        marked_len: usize,
        selected: Option<Range<usize>>,
    ) {
        self.edit(r, replacement, Change::Composition);
        let start = self.cursor().saturating_sub(replacement.len());
        let s = &replacement[..marked_len];
        self.sel = Selection::caret(start + s.len());
        self.marked = (!s.is_empty()).then_some(start..start + s.len());
        if let Some(sel) = selected {
            let base = self.to_utf16(start);
            let len = s.encode_utf16().count();
            self.sel = self
                .byte_range(base + sel.start.min(len)..base + sel.end.min(len))
                .into()
        }
    }
    pub fn can_undo(&self, redo: bool) -> bool {
        if redo {
            !self.redo.is_empty()
        } else {
            !self.undo.is_empty()
        }
    }
    pub fn undo(&mut self, redo: bool) {
        if self.readonly {
            return;
        }
        let state = if redo {
            self.redo.pop()
        } else {
            self.undo.pop()
        };
        if let Some(s) = state {
            if redo {
                self.undo.push(self.state())
            } else {
                self.redo.push(self.state())
            }
            self.text = s.text;
            self.sel = s.sel;
            self.missing_cell = None;
            self.upstream = false;
            self.version = s.version;
            self.last = None;
            self.marked = None;
            self.revision += 1;
            self.last_edit = Instant::now();
            self.index = Index::with_extensions(
                &self.source(),
                self.index.strict,
                self.index.remap,
                self.index.extensions,
            );
            self.eol = s.eol;
        }
    }
    pub fn erase(&mut self, right: bool, word: bool, pair: bool) {
        let mut r = self.sel.range();
        if r.is_empty() {
            if right {
                r.end = self.step(r.end, true, word)
            } else {
                r.start = self.step(r.start, false, word);
                if pair && !word {
                    let end = self.step(r.end, true, false);
                    if matches!(
                        self.slice(r.start..end).as_str(),
                        "()" | "[]"
                            | "{}"
                            | "**"
                            | "__"
                            | "``"
                            | "\"\""
                            | "''"
                            | "“”"
                            | "‘’"
                            | "（）"
                            | "「」"
                            | "【】"
                            | "~~"
                            | "$$"
                    ) {
                        r.end = end
                    }
                }
            }
        }
        self.edit(r, "", Change::Erase);
    }
    pub fn surround(&mut self, l: &str, r: &str) {
        if self.readonly {
            return;
        }
        let sel = self.sel.range();
        let v = self.selected();
        let (a, b) = (
            sel.start.saturating_sub(l.len()),
            sel.end.saturating_add(r.len()),
        );
        if sel.start >= l.len()
            && b <= self.len()
            && self.slice(a..sel.start) == l
            && self.slice(sel.end..b) == r
        {
            self.replace(a..b, &v);
            self.select(a..a + v.len())
        } else if v.len() >= l.len() + r.len() && v.starts_with(l) && v.ends_with(r) {
            let s = &v[l.len()..v.len() - r.len()];
            self.insert(s);
            self.select(sel.start..sel.start + s.len());
        } else {
            self.insert(&format!("{l}{v}{r}"));
            let start = self.cursor() - r.len() - v.len();
            self.select(start..start + v.len());
        }
    }
    pub fn pair(&mut self, s: &str, smart: bool) -> bool {
        if self.readonly || self.marked.is_some() || s.chars().count() != 1 {
            return false;
        }
        let selection = self.sel.range();
        let p = selection.start;
        let prev = self.slice(self.step(p, false, false)..p);
        let next = self.slice(selection.end..self.step(selection.end, true, false));
        if selection.is_empty() && next == s && ")]}”’」）】\"'`*$_".contains(s) {
            // A second * or _ between empty delimiters produces strong emphasis.
            // A delimiter at the end of completed text steps over its closing mark.
            let expand = matches!(s, "*" | "_")
                && prev == s
                && (p == 1
                    || self
                        .slice(self.step(p - 1, false, false)..p - 1)
                        .ends_with(|ch: char| ch.is_whitespace() || "({[“‘（「【".contains(ch)));
            if !expand {
                self.to(p + s.len(), false);
                return true;
            }
        }
        let close = match s {
            "(" => ")",
            "[" => "]",
            "{" => "}",
            "（" => "）",
            "【" => "】",
            "「" => "」",
            "“" => "”",
            "‘" => "’",
            "'" | "\""
                if !smart && (!selection.is_empty() || !prev.ends_with(char::is_alphanumeric)) =>
            {
                s
            }
            "`" if prev != "`" || !selection.is_empty() => "`",
            "*" | "_" | "$"
                if !selection.is_empty()
                    || (!prev.ends_with(char::is_alphanumeric) && prev != "\\") =>
            {
                s
            }
            "~" | "=" | "^" if !selection.is_empty() => s,
            _ => return false,
        };
        if selection.is_empty() && next.starts_with(char::is_alphanumeric) {
            return false;
        }
        let backwards = self.sel.anchor > self.sel.head;
        let text = self.selected();
        self.insert(&format!("{s}{text}{close}"));
        let end = self.cursor() - close.len();
        let start = end - text.len();
        self.select(if backwards {
            Selection {
                anchor: end,
                head: start,
            }
        } else {
            Selection {
                anchor: start,
                head: end,
            }
        });
        true
    }
    /// Insert at a block boundary and leave the caret in a new paragraph.
    /// In source view the same shortcuts work on individual lines.
    pub fn insert_paragraph(&mut self, above: bool, source: bool) {
        if self.readonly {
            return;
        }
        let r = if source {
            self.current()
        } else {
            self.paragraph()
        };
        let pos = if above { r.start } else { r.end };
        let mut previous = if above { 0 } else { 1 };
        let mut next = 1 - previous;
        if !source {
            previous *= 2;
            next *= 2;
            let line = self.line(pos);
            if above && line > 0 && self.index.lines[line - 1].kind != crate::markdown::Kind::Empty
            {
                previous += 1;
            } else if !above
                && self
                    .index
                    .lines
                    .get(line + 1)
                    .is_some_and(|l| l.kind != crate::markdown::Kind::Empty)
            {
                next += 1;
            }
        }
        self.replace(pos..pos, &self.eol.repeat(previous + next));
        self.to(pos + self.eol.len() * previous, false);
    }
    pub fn enter(&mut self, soft: bool, source: bool, auto_indent: bool) {
        self.enter_syntax(soft, source, auto_indent, false)
    }
    pub fn enter_syntax(&mut self, soft: bool, source: bool, auto_indent: bool, repeat_one: bool) {
        self.enter_indented(soft, source, auto_indent, repeat_one, None)
    }
    pub fn enter_indented(
        &mut self,
        soft: bool,
        source: bool,
        auto_indent: bool,
        repeat_one: bool,
        continuation_indent: Option<usize>,
    ) {
        use crate::markdown::Kind;
        if self.readonly {
            return;
        }
        let pos = self.sel.range().start;
        let n = self.line(pos);
        let l = &self.index.lines[n];
        let eol = self.eol;
        let indent = &l.raw[..l.raw.len() - l.raw.trim_start().len()];
        let at_end = pos == l.end();
        if !source
            && self.sel.empty()
            && pos >= l.start + l.prefix
            && matches!(
                l.kind,
                Kind::Plain | Kind::Item | Kind::Quote | Kind::Alert(_) | Kind::Empty
            )
            && (soft
                || matches!(l.kind, Kind::Plain | Kind::Empty)
                || l.list()
                    .is_some_and(|p| p.marker.is_none() && !l.content().is_empty()))
        {
            let owner = self.index.list_owner(n);
            if let Some((item, number)) = owner
                && let Some(mut pref) = item.list()
            {
                if soft {
                    let pad = if let (Some(size), Some(marker)) = (continuation_indent, pref.marker)
                    {
                        let unit = if size == 0 {
                            "\t".into()
                        } else {
                            " ".repeat(size.min(16))
                        };
                        format!("{}{}", &item.raw[..marker], unit)
                    } else {
                        crate::markdown::lists::continuation_prefix(item, &pref)
                    };
                    self.insert(&format!("{eol}{pad}"));
                } else {
                    if let Some((count, _)) = pref.number.as_mut() {
                        *count = if repeat_one { 0 } else { number }
                    }
                    let next = pref.next(&item.raw);
                    if l.raw.trim().is_empty() {
                        self.replace(l.start..l.end(), &next)
                    } else {
                        self.insert(&format!("{eol}{next}"))
                    }
                }
                return;
            }
            if soft && matches!(l.kind, Kind::Quote | Kind::Alert(_)) {
                self.insert(&format!("{eol}{}", &l.raw[..l.prefix]));
                return;
            }
        }
        if !source && !soft && self.sel.empty() {
            if n == 0 && at_end && l.raw == "---" && l.kind != Kind::Meta {
                let tail = if pos == self.len() { eol } else { "" };
                self.insert(&format!("{eol}{eol}---{tail}"));
                self.to(pos + eol.len(), false);
                return;
            }
            if matches!(l.kind, Kind::Heading(_)) && pos == l.start + l.prefix && !at_end {
                let start = l.start;
                self.replace(start..start, eol);
                self.to(start, false);
                return;
            }
            if matches!(l.kind, Kind::Heading(_))
                && l.prefix == 0
                && self
                    .index
                    .lines
                    .get(n + 1)
                    .is_some_and(|rule| rule.kind == Kind::Setext)
            {
                self.split_setext(n, pos);
                return;
            }
            if matches!(l.kind, Kind::Item | Kind::Quote | Kind::Alert(_))
                && let Some(prefix) = l.list()
            {
                if prefix.len == l.raw.len() {
                    let keep = if l.raw.trim_start().starts_with(['>', '》', '〉', '＞']) {
                        prefix
                            .marker
                            .or_else(|| l.raw.rfind(['>', '》', '〉', '＞']))
                            .unwrap_or(0)
                    } else {
                        0
                    };
                    self.replace(l.start + keep..l.end(), "");
                    return;
                }
                if pos >= l.start + prefix.len {
                    let mut prefix = prefix;
                    if let Some((number, _)) = prefix.number.as_mut()
                        && let Some((_, count)) = self.index.list_owner(n)
                    {
                        *number = if repeat_one { 0 } else { count };
                    }
                    let follow = prefix.next(&l.raw);
                    self.insert(&format!("{eol}{follow}"));
                    return;
                }
            }
            if at_end && matches!(l.kind, Kind::FenceStart(_) | Kind::MathStart) {
                let last = &self.index.lines[self.index.group(n).end - 1];
                let closing = match l.kind {
                    Kind::MathStart if l.raw.trim() == r"\[" => format!(r"{indent}\]"),
                    Kind::MathStart => format!("{indent}$$"),
                    _ => l.raw[..l.prefix].to_owned(),
                };
                let inside = if auto_indent { indent } else { "" };
                let start = pos + eol.len() + inside.len();
                if matches!(last.kind, Kind::FenceEnd | Kind::MathEnd) {
                    self.insert(&format!("{eol}{inside}"))
                } else {
                    self.insert(&format!("{eol}{inside}{eol}{closing}"));
                }
                self.to(start, false);
                return;
            }
        }
        let continuation = if auto_indent && pos >= l.start + indent.len() {
            indent
        } else {
            ""
        };
        let blank = !source && !soft && !l.kind.fenced() && !l.raw.trim().is_empty();
        let s = format!("{eol}{}{continuation}", if blank { eol } else { "" });
        self.insert(&s)
    }
    pub fn style_range(&self) -> Option<Range<usize>> {
        use crate::markdown::{
            BOLD, COMMENT, FOOT, INLINE_CODE, ITALIC, LINK, MARK, MATH, STRIKE, SUB, SUP, UNDER,
        };
        let selected = self.sel.range();
        let line = &self.index.lines[self.line(selected.start)];
        let marks = line
            .marks
            .iter()
            .filter(|m| {
                m.flags
                    & (BOLD
                        | ITALIC
                        | INLINE_CODE
                        | STRIKE
                        | UNDER
                        | MARK
                        | LINK
                        | SUB
                        | SUP
                        | MATH
                        | COMMENT
                        | FOOT)
                    != 0
            })
            .map(|m| m.ranges(line).0)
            .filter(|outer| outer.start <= selected.start && outer.end >= selected.end);
        marks.min_by_key(|r| r.len())
    }
    pub fn paragraph(&self) -> Range<usize> {
        let r = self.index.paragraph(self.line(self.cursor()));
        self.index.lines[r.start].start..self.index.lines[r.end - 1].end()
    }
    pub fn footnote(&mut self) {
        if self.readonly {
            return;
        }
        let mut taken = std::collections::HashSet::new();
        for l in &self.index.lines {
            if l.kind.fenced() {
                continue;
            }
            for (_, rest) in l.raw.match_indices("[^").map(|(i, _)| (i, &l.raw[i + 2..])) {
                if let Some((id, _)) = rest.split_once(']')
                    && let Ok(n) = id.parse::<usize>()
                {
                    taken.insert(n);
                }
            }
        }
        let i = (1..).find(|i| !taken.contains(i)).unwrap();
        let p = self.sel.range().end;
        let rest = self.slice(p..self.len());
        let e = self.eol;
        let mut s = format!("[^{i}]{rest}");
        if !s.ends_with(e) {
            s.push_str(e)
        }
        if !s.strip_suffix(e).unwrap().ends_with(e) {
            s.push_str(e)
        }
        s.push_str(&format!("[^{i}]: "));
        let end = s.len();
        if rest.ends_with(e) {
            s.push_str(e)
        }
        self.replace(p..self.len(), &s);
        self.to(p + end, false);
    }
    pub fn change_eol(&mut self, crlf: bool) {
        if self.readonly {
            return;
        }
        let coords = |p: usize| {
            let line = self.line(p);
            let bounds = self.line_bounds(line);
            (line, p.min(bounds.end) - bounds.start)
        };
        let (anchor, head) = (coords(self.sel.anchor), coords(self.sel.head));
        let eol = if crlf { "\r\n" } else { "\n" };
        let s = self.source().replace("\r\n", "\n").replace('\n', eol);
        self.replace(0..self.len(), &s);
        self.eol = eol;
        self.select(Selection {
            anchor: self.line_bounds(anchor.0).start + anchor.1,
            head: self.line_bounds(head.0).start + head.1,
        });
    }
}

#[cfg(test)]
mod link_rewrites {
    use super::*;
    #[test]
    fn maps_both_ends_across_url_edits_and_roundtrips_history() {
        let raw = "头部\r\n![一](a.png)\r\n🌊\r\n![二](long name)\r\n末尾  \r\n";
        let edited = raw
            .replace("a.png", "assets/第一张.png")
            .replace("long name", "b");
        let mut doc = Document::new(&format!("\u{feff}{raw}"));
        let a = raw.find("a.png").unwrap();
        let b = raw.find("long name").unwrap();
        let old = Selection {
            anchor: b + 9,
            head: a,
        };
        doc.select(old);
        let edits = vec![
            (b..b + 9, "b".into()),
            (a..a + 5, "assets/第一张.png".into()),
        ];
        assert!(doc.rewrite_destinations(edits.clone()));
        let new = Selection {
            anchor: edited.find("(b)").unwrap() + 2,
            head: a,
        };
        assert_eq!(doc.sel, new);
        assert_eq!(doc.disk_text(), format!("\u{feff}{edited}"));
        doc.undo(false);
        assert_eq!(doc.sel, old);
        assert_eq!(doc.source(), raw);
        doc.undo(true);
        assert_eq!(doc.sel, new);
        assert_eq!(doc.disk_text(), format!("\u{feff}{edited}"));
        doc.undo(false);
        doc.to(a + 2, false);
        assert!(doc.rewrite_destinations(edits.clone()));
        assert_eq!(doc.sel, Selection::caret(a + "assets/第一张.png".len()));
        doc.undo(false);
        doc.select(a + 2..b + 3);
        assert!(doc.rewrite_destinations(edits));
        assert_eq!(doc.sel.range(), new.range());
    }
    #[test]
    fn rejects_stale_offsets_and_preserves_unmodified_selection() {
        let raw = "一![.](abc)";
        let mut doc = Document::new(raw);
        doc.select(0..3);
        let pos = raw.find("abc").unwrap();
        for bad in [0..1, pos + 1..pos + 3, pos..raw.len() + 10] {
            assert!(!doc.rewrite_destinations(vec![(pos..pos + 3, "x".into()), (bad, "y".into())]));
            assert_eq!(doc.source(), raw);
            assert_eq!(doc.selected(), "一");
        }
        assert!(!doc.rewrite_destinations(vec![(pos..pos + 3, "abc".into())]));
        assert_eq!(doc.selected(), "一");
        assert!(!doc.can_undo(false));
    }
}
