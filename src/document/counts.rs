use super::{Document, Range, UnicodeSegmentation};
use crate::markdown::{Features, Kind, Line, project};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub words: usize,
    pub chars: usize,
}

impl Counts {
    fn plus(self, other: Self) -> Self {
        Self {
            words: self.words + other.words,
            chars: self.chars + other.chars,
        }
    }
    fn minus(self, previous: Self) -> Self {
        Self {
            words: self.words - previous.words,
            chars: self.chars - previous.chars,
        }
    }

    fn row(line: &Line, range: Range<usize>, features: Features) -> Self {
        let len = line.raw.len();
        let start = range.start.min(len);
        let end = range.end.min(len);
        let chars = line.raw[start..end].graphemes(true).count() + usize::from(range.end > len);
        // Count words in the projection of the complete line. Re-parsing a
        // selection by itself would turn the hidden URL of a link into words.
        let from = start.max(line.prefix);
        let words = if from >= end
            || matches!(
                line.kind,
                Kind::Meta
                    | Kind::Rule
                    | Kind::FenceStart(_)
                    | Kind::FenceEnd
                    | Kind::Delimiter
                    | Kind::Setext
                    | Kind::Toc
                    | Kind::Reference
            ) {
            0
        } else if line.marks.is_empty() {
            line.raw[from..end].unicode_words().count()
        } else {
            let p = project(line, None, line.prefix..len, features);
            p.text[p.visible_at(from)..p.visible_at(end)]
                .unicode_words()
                .count()
        };
        Self { words, chars }
    }
}

/// Prefix sums make dragging a selection independent of its line count.
/// Only a selection's two boundary lines can have partially selected words.
#[derive(Default)]
pub struct WordCounter {
    generation: u64,
    features: Features,
    sums: Vec<Counts>,
}

impl WordCounter {
    pub fn count(&mut self, d: &Document, features: Features) -> (Counts, Option<Counts>) {
        let index = &d.index;
        if self.generation != index.generation || self.features != features {
            let previous = std::mem::take(&mut self.sums);
            let generation = if self.features == features {
                self.generation
            } else {
                0
            };
            self.sums.reserve(index.lines.len() + 1);
            let mut sum = Counts::default();
            self.sums.push(sum);
            for (n, line) in index.lines.iter().enumerate() {
                let old = index.previous_line(generation, previous.len().saturating_sub(1), n);
                let counts = match old {
                    Some(i) if i + 1 < previous.len() => previous[i + 1].minus(previous[i]),
                    _ => Counts::row(line, 0..line.raw.len() + line.eol, features),
                };
                sum = sum.plus(counts);
                self.sums.push(sum);
            }
            self.generation = index.generation;
            self.features = features;
        }
        let total = self.sums[d.lines()];
        let range = d.sel.range();
        if range.is_empty() {
            return (total, None);
        }
        let first = d.line(range.start);
        let last = d.line(range.end - 1);
        let boundary = |n: usize| {
            let line = &index.lines[n];
            let start = range.start.saturating_sub(line.start);
            let end = (range.end - line.start).min(line.raw.len() + line.eol);
            if start == 0 && end == line.raw.len() + line.eol {
                self.sums[n + 1].minus(self.sums[n])
            } else {
                Counts::row(line, start..end, features)
            }
        };
        let selected = if first == last {
            boundary(first)
        } else {
            boundary(first)
                .plus(self.sums[last].minus(self.sums[first + 1]))
                .plus(boundary(last))
        };
        (total, Some(selected))
    }
}
