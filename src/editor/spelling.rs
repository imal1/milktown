use super::*;
use crate::markdown::{COMMENT, FOOT, HTML, IMAGE, INLINE_CODE, LINK, MATH, SWAP};

// NSSpellChecker reports UTF-16 ranges. Keep them in the document's coordinate
// system by replacing non-prose fragments with exactly that many spaces.
fn prose(doc: &Document) -> String {
    let mut text = String::with_capacity(doc.len());
    let mut omit = Vec::new();
    for line in &doc.index.lines {
        let raw = &line.raw;
        omit.clear();
        if line.kind.fenced()
            || matches!(
                line.kind,
                Kind::Image(_)
                    | Kind::Html
                    | Kind::MathSingle
                    | Kind::Rule
                    | Kind::Delimiter
                    | Kind::Toc
                    | Kind::Setext
            )
            || line.kind == Kind::Reference && !raw.trim_start().starts_with("[^")
        {
            omit.push(0..raw.len());
        } else {
            if line.prefix != 0 {
                omit.push(0..line.prefix);
            }
            if line.kind == Kind::Reference
                && let Some(end) = raw.find("]:")
            {
                omit.push(0..end + 2);
            }
            for m in &line.marks {
                if m.flags & (INLINE_CODE | IMAGE | MATH | COMMENT | FOOT | SWAP | HTML) != 0
                    || m.flags & LINK != 0
                        && (m.inner == m.outer || raw[m.outer.clone()].starts_with('<'))
                {
                    omit.push(m.outer.clone());
                } else {
                    if m.outer.start < m.inner.start {
                        omit.push(m.outer.start..m.inner.start)
                    }
                    if m.inner.end < m.outer.end {
                        omit.push(m.inner.end..m.outer.end)
                    }
                }
            }
        }
        omit.sort_unstable_by_key(|r| r.start);
        let mut at = 0;
        for r in &omit {
            if at >= r.end {
                continue;
            }
            if at < r.start {
                text.push_str(&raw[at..r.start]);
                at = r.start;
            }
            text.extend(std::iter::repeat_n(
                ' ',
                raw[at..r.end].encode_utf16().count(),
            ));
            at = r.end;
        }
        text.push_str(&raw[at..]);
        match line.eol {
            2 => text.push_str("\r\n"),
            1 => text.push('\n'),
            _ => (),
        }
    }
    text
}

#[derive(Default)]
pub(super) struct Spelling {
    tag: Option<i64>,
    revision: Option<(u64, bool)>,
    pending: Option<u64>,
    ranges: Vec<(Range<usize>, bool)>,
    navigate: bool,
}
impl Spelling {
    pub(super) fn tag(&mut self) -> i64 {
        *self
            .tag
            .get_or_insert_with(|| mac::call("spell-tag", json!({})).as_i64().unwrap_or(0))
    }
    pub(super) fn invalidate(&mut self) {
        self.revision = None;
        self.navigate = false;
        self.ranges.clear();
        if let Some(id) = self.pending.take() {
            mac::forget(id)
        }
    }
    fn valid(&self, doc: &Document) -> bool {
        doc.marked.is_none()
            && self
                .revision
                .is_some_and(|(generation, _)| generation == doc.index.generation)
    }
    pub(super) fn ranges(&self, doc: &Document, enabled: bool) -> &[(Range<usize>, bool)] {
        if enabled && self.valid(doc) {
            &self.ranges
        } else {
            &[]
        }
    }
    pub(super) fn word(&self, doc: &Document) -> Range<usize> {
        if self.valid(doc)
            && let Some((r, _)) = self.ranges.iter().find(|(r, grammar)| {
                !grammar && (r.contains(&doc.cursor()) || *r == doc.sel.range())
            })
        {
            return r.clone();
        }
        doc.word(doc.cursor())
    }
    fn collect(&mut self, doc: &Document, reply: &Value) {
        self.ranges = reply["ranges"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|item| {
                let r = doc.byte_range(item[0].as_u64()? as usize..item[1].as_u64()? as usize);
                (!r.is_empty()).then_some((r, item[2].as_bool().unwrap_or(false)))
            })
            .collect();
        self.ranges.sort_unstable_by_key(|(r, _)| r.start);
        self.ranges.dedup();
    }
}
impl Drop for Spelling {
    fn drop(&mut self) {
        self.invalidate();
        if let Some(tag) = self.tag.take() {
            mac::call("spell-close", json!({"tag":tag}));
        }
    }
}

impl Editor {
    pub(super) fn check_spelling(&mut self, jump: bool, w: &mut Window, cx: &mut Context<Self>) {
        if self.settings || self.doc.marked.is_some() {
            return;
        }
        let grammar = self.prefs.on("grammar");
        let revision = (self.doc.index.generation, grammar);
        if self.spelling.revision.is_some_and(|r| r != revision) {
            self.spelling.invalidate();
        }
        self.spelling.navigate |= jump;
        if !self.spelling.navigate && !self.prefs.on("spell") {
            return;
        }
        if self.spelling.revision.is_none() {
            if !self.spelling.navigate && self.doc.last_edit.elapsed() < Duration::from_millis(450)
            {
                return;
            }
            self.spelling.revision = Some(revision);
            if !self.doc.is_empty() {
                let args =
                    json!({"text":prose(&self.doc),"tag":self.spelling.tag(),"grammar":grammar});
                self.spelling.pending = Some(mac::start(None, "spell", args));
                return;
            }
        }
        if let Some(id) = self.spelling.pending {
            let Some(reply) = mac::take(id) else {
                return;
            };
            self.spelling.pending = None;
            self.spelling.collect(&self.doc, &reply);
            cx.notify();
        }
        if std::mem::take(&mut self.spelling.navigate) {
            let end = self.doc.sel.range().end;
            let errors = &self.spelling.ranges;
            if let Some((range, _)) = errors
                .iter()
                .find(|(r, _)| r.start >= end)
                .or_else(|| errors.first())
            {
                self.field = None;
                self.doc.select(range.clone());
                self.changed(false, w, cx)
            } else {
                self.notify(self.tr("No spelling errors found", "未发现拼写错误"));
                cx.notify()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn spelling_is_prose_only_and_preserves_utf16_offsets() {
        let doc = Document::new(
            "---\r\nkey: blocked\r\n---\r\n\r\n# Hello 🌊 \r\n`blocked🎗️` **sample** [read](urlblocked) https://blocked.test \r\n\r\n```rust\r\nblocked\r\n```\r\n\r\n[^foo]: notes\r\n$blocked$ final",
        );
        let visible = prose(&doc);
        assert!(!visible.contains("blocked"), "{visible}");
        let source = doc.source();
        assert_eq!(
            source.encode_utf16().count(),
            visible.encode_utf16().count()
        );
        for value in ["Hello", "sample", "read", "notes", "final"] {
            let offset = visible.find(value).unwrap();
            assert_eq!(
                doc.to_utf16(source.find(value).unwrap()),
                visible[..offset].encode_utf16().count()
            )
        }
    }
}
