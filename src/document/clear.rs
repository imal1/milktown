//! Clear formatting without serializing rendered text. A selection can start
//! inside one style and end inside another, across line or cell boundaries.
use super::{Document, Range};
use crate::markdown::{
    BOLD, COMMENT, FOOT, IMAGE, INLINE_CODE, ITALIC, Kind, LINK, MARK, MATH, STRIKE, SUB, SUP,
    UNDER,
};

struct Style {
    outer: Range<usize>,
    inner: Range<usize>,
    cell_code: bool,
}

impl Document {
    pub fn clear_format(&mut self) {
        if self.readonly {
            return;
        }
        let selection = self.sel.range();
        let caret = selection.is_empty();
        let mut styles = Vec::new();
        for line in &self.index.lines[self.line(selection.start)..=self.line(selection.end)] {
            if matches!(line.kind, Kind::Reference | Kind::Image(_)) {
                continue;
            }
            for m in &line.marks {
                if m.flags & (IMAGE | FOOT) != 0
                    || m.flags
                        & (BOLD
                            | ITALIC
                            | STRIKE
                            | INLINE_CODE
                            | LINK
                            | MATH
                            | COMMENT
                            | UNDER
                            | MARK
                            | SUP
                            | SUB)
                        == 0
                {
                    continue;
                }
                let (outer, mut inner) = m.ranges(line);
                if outer == inner
                    || if caret {
                        selection.start < outer.start || selection.start > outer.end
                    } else {
                        selection.start >= inner.end || selection.end <= inner.start
                    }
                {
                    continue;
                }
                // A multiline mark is repeated on every line of the span.
                if line.start > selection.start && outer.start < line.start {
                    continue;
                }
                if m.flags & COMMENT != 0
                    && inner.len() >= 2
                    && self.slice(inner.start..inner.start + 1) == " "
                    && self.slice(inner.end - 1..inner.end) == " "
                {
                    inner.start += 1;
                    inner.end -= 1;
                }
                styles.push(Style {
                    outer,
                    inner,
                    cell_code: line.kind == Kind::Table && m.flags & INLINE_CODE != 0,
                });
            }
        }
        if styles.is_empty() {
            return;
        }
        // Inner delimiters come off first. Move split points over removed
        // delimiters and spaces so a retained emphasis run stays valid.
        styles.sort_unstable_by_key(|m| m.outer.len());
        let mut left = selection.start;
        let mut right = selection.end;
        let mut reopened = 0;
        let mut edits = Vec::new();
        for Style {
            outer,
            inner,
            cell_code,
        } in styles
        {
            let leading = outer.start..inner.start;
            let trailing = inner.end..outer.end;
            let a = if !caret && left > inner.start && left <= inner.end {
                inner.start + self.slice(inner.start..left).trim_end().len()
            } else {
                inner.start
            };
            let b = if !caret && right < inner.end && right >= inner.start {
                inner.end - self.slice(right..inner.end).trim_start().len()
            } else {
                inner.end
            };
            if a > inner.start {
                edits.push((a..a, self.slice(trailing.clone()), outer.len()));
                left = a
            } else {
                edits.push((leading.clone(), String::new(), 0));
                left = left.min(outer.start);
            }
            if b < inner.end {
                let open = self.slice(leading);
                if b == selection.end {
                    reopened += open.len()
                }
                edits.push((b..b, open, usize::MAX - outer.len()));
                right = b;
            } else {
                edits.push((trailing, String::new(), 0));
                right = right.max(outer.end);
            }
            if cell_code && a < b {
                // Backtick-delimited pipes become structural outside code.
                let mut escaped = false;
                for (i, c) in self.slice(a..b).char_indices() {
                    if c == '|' && !escaped {
                        edits.push((a + i..a + i, "\\".into(), usize::MAX));
                    }
                    escaped = c == '\\' && !escaped;
                }
            }
        }
        edits.sort_by_key(|(r, _, priority)| (r.start, r.end, *priority));
        // Invalid or partially typed HTML can produce overlapping markers.
        // Never use an ambiguous range as an editing instruction.
        if edits.windows(2).any(|p| p[0].0.end > p[1].0.start) {
            return;
        }
        let reversed = self.sel.head < self.sel.anchor;
        self.markers(edits.into_iter().map(|(r, s, _)| (r, s)).collect());
        if reopened > 0 {
            let mut after = self.sel;
            let end = if reversed {
                &mut after.anchor
            } else {
                &mut after.head
            };
            *end = end.saturating_sub(reopened);
            self.select(after);
        }
    }
}
