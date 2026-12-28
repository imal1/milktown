//! A GPUI ShapedLine has one font size. Keep separately sized fragments
//! for painting and assemble their glyph positions for wrapping and input.
//! All indices here are bytes of Projection::text, never Markdown offsets.
use super::{
    ATTACHMENT, Brush, INLINE_CODE, MARK, Projection, Rect, SWAP, ShapedLine, Style, Theme, Window,
    px, shape, wrap,
};
use gpui::{LineLayout, ShapedRun};
use std::{ops::Range, sync::Arc};
use unicode_segmentation::UnicodeSegmentation;

pub(super) struct Piece {
    line: ShapedLine,
    kind: u32,
    left: f32,
    right: f32,
    x: f32,
}
impl Piece {
    fn end(&self) -> f32 {
        self.x + f32::from(self.line.width()) + self.right
    }
    pub(super) fn draw(&self, b: &mut Brush, r: Rect, y: f32, t: &Theme, size: f32) {
        let dy = if self.kind == INLINE_CODE {
            t.inline_code.shift * size / t.size
        } else {
            0.
        };
        b.draw(&self.line, r.x + self.x, y + dy, r.h)
    }
    pub(super) fn background(&self, b: &mut Brush, r: Rect, t: &Theme, size: f32) {
        let (skin, color) = match self.kind {
            INLINE_CODE => (&t.inline_code, t.inline),
            MARK => (&t.highlight, t.mark),
            _ => return,
        };
        let scale = size / t.size;
        let height = (skin.height * size).min(r.h + 2. * scale);
        let tile = Rect::new(
            r.x + self.x - self.left,
            r.y + (r.h - height) * 0.5,
            self.left + f32::from(self.line.width()) + self.right,
            height,
        );
        if skin.border > 0. {
            b.stroke(
                tile,
                skin.radius * scale,
                color,
                skin.edge,
                skin.border * scale,
            );
        } else {
            b.round(tile, skin.radius * scale, color)
        }
    }
}

fn kind(flags: u32) -> u32 {
    if flags & INLINE_CODE != 0 {
        INLINE_CODE
    } else {
        flags & MARK
    }
}

/// Large paragraphs are shaped at stable whitespace boundaries. This lets
/// GPUI reuse the other chunks of the same paragraph across an insertion.
/// Do not split a ligature, a joined sequence, or an attachment.
fn chunk_end(p: &Projection, start: usize, limit: usize) -> usize {
    if limit - start < 1024 {
        return limit;
    }
    let rest = &p.text[start..limit];
    let mut nearest = None;
    for (i, g) in rest.grapheme_indices(true) {
        let end = start + i + g.len();
        if i < 256 {
            continue;
        }
        let word = g == " "
            || g == "\t"
            || matches!(
                g.chars().next(),
                Some('\u{3000}'..='\u{30ff}' | '\u{3400}'..='\u{9fff}')
            );
        if !word && i < 1024 {
            continue;
        }
        let j = p.spans.partition_point(|s| s.show.end <= end);
        if p.spans
            .get(j)
            .is_some_and(|s| s.show.start < end && s.flags & (SWAP | ATTACHMENT) != 0)
        {
            continue;
        }
        nearest = Some(end);
        if i >= 480
            || rest
                .as_bytes()
                .get(i.wrapping_sub(1))
                .is_some_and(|b| b % 8 == 0)
        {
            break;
        }
    }
    nearest.unwrap_or(limit)
}

fn plan(window: &Window, p: &Projection, style: Style, t: &Theme) -> Option<Vec<Piece>> {
    let long = p.text.len() > 3072;
    if p.text.is_empty() || (!long && !p.spans.iter().any(|s| kind(s.flags) != 0)) {
        return None;
    }
    // Let CoreText place the complete bidi paragraph in visual order.
    if p.text.chars().any(|c| matches!(c,'\u{0590}'..='\u{08ff}'|'\u{200f}'|'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'|'\u{fb1d}'..='\u{fdff}'|'\u{fe70}'..='\u{feff}'|'\u{10800}'..='\u{10fff}'|'\u{1e800}'..='\u{1eeff}')){return None}
    let mut pieces = Vec::new();
    let mut i = 0;
    while let Some(span) = p.spans.get(i) {
        let flag = kind(span.flags);
        let mut start = span.show.start;
        i += 1;
        while i < p.spans.len() && kind(p.spans[i].flags) == flag {
            i += 1
        }
        let limit = p.spans[i - 1].show.end;
        let (scale, mut left, right) = match flag {
            INLINE_CODE => (t.inline_code.scale, t.inline_code.left, t.inline_code.right),
            MARK => (t.highlight.scale, t.highlight.left, t.highlight.right),
            _ => (1., 0., 0.),
        };
        while start < limit {
            let end = if long {
                chunk_end(p, start, limit)
            } else {
                limit
            };
            let part = p.part(start..end);
            let line = shape(
                window,
                &part,
                Style {
                    size: style.size * scale,
                    ..style
                },
                t,
            );
            if line.len() != part.text.len()
                || !line
                    .runs
                    .iter()
                    .flat_map(|r| r.glyphs.iter().map(|g| g.index))
                    .is_sorted()
            {
                return None;
            }
            pieces.push(Piece {
                line,
                kind: flag,
                left: left * style.size,
                right: if end == limit { right * style.size } else { 0. },
                x: 0.,
            });
            left = 0.;
            start = end;
        }
    }
    let len: usize = pieces.iter().map(|p| p.line.len()).sum();
    (len == p.text.len()).then_some(pieces)
}

fn assemble(text: &str, size: f32, pieces: &mut [Piece]) -> ShapedLine {
    let mut metrics = LineLayout {
        font_size: px(size),
        ..Default::default()
    };
    let mut x = 0.;
    for piece in pieces {
        piece.x = x + piece.left;
        let line = &piece.line;
        metrics.ascent = metrics.ascent.max(line.ascent);
        metrics.descent = metrics.descent.max(line.descent);
        for run in &line.runs {
            let offset = metrics.len;
            metrics.runs.push(ShapedRun {
                font_id: run.font_id,
                glyphs: run
                    .glyphs
                    .iter()
                    .cloned()
                    .map(|mut glyph| {
                        glyph.index += offset;
                        glyph.position.x += px(piece.x);
                        glyph
                    })
                    .collect(),
            });
        }
        metrics.len += line.len();
        x = piece.end();
    }
    metrics.width = px(x);
    let mut out = ShapedLine::default();
    out.text = text.to_owned().into();
    *out = Arc::new(metrics);
    out
}

pub(super) struct Composed {
    pub range: Range<usize>,
    pub line: ShapedLine,
    pub pieces: Vec<Piece>,
}

impl Composed {
    // Full justification changes the logical line's glyph advances. Reapply
    // the same positions to the independently painted, decorated fragments.
    pub(super) fn sync_positions(&mut self) {
        let mut next = self
            .line
            .runs
            .iter()
            .flat_map(|r| r.glyphs.iter())
            .map(|g| g.position.x)
            .peekable();
        for piece in &mut self.pieces {
            let line = &mut piece.line;
            if let Some(first) = line.runs.iter().flat_map(|r| r.glyphs.iter()).next()
                && let Some(x) = next.peek()
            {
                piece.x = f32::from(*x - first.position.x)
            }
            let runs = line
                .runs
                .iter()
                .map(|r| ShapedRun {
                    font_id: r.font_id,
                    glyphs: r
                        .glyphs
                        .iter()
                        .cloned()
                        .map(|mut g| {
                            g.position.x = next.next().unwrap() - px(piece.x);
                            g
                        })
                        .collect(),
                })
                .collect();
            **line = Arc::new(LineLayout {
                font_size: line.font_size,
                ascent: line.ascent,
                descent: line.descent,
                len: line.len(),
                width: line.width(),
                runs,
            })
        }
    }
}

pub(super) fn measure(
    window: &Window,
    p: &Projection,
    style: Style,
    t: &Theme,
) -> Option<ShapedLine> {
    let mut pieces = plan(window, p, style, t)?;
    Some(assemble(&p.text, style.size, &mut pieces))
}

pub(super) fn layout(
    window: &Window,
    p: &Projection,
    style: Style,
    t: &Theme,
    width: f32,
    indent: f32,
) -> Option<Vec<Composed>> {
    let mut pieces = plan(window, p, style, t)?;
    let whole = assemble(&p.text, style.size, &mut pieces);
    let ranges = wrap(p, &whole, width, indent);
    if ranges.len() == 1 {
        return Some(vec![Composed {
            range: 0..p.text.len(),
            line: whole,
            pieces,
        }]);
    }
    let mut rows: Vec<_> = ranges
        .into_iter()
        .map(|range| Composed {
            range,
            line: Default::default(),
            pieces: Vec::new(),
        })
        .collect();
    let mut start = 0;
    let mut row = 0;
    for piece in pieces {
        let end = start + piece.line.len();
        if end <= rows[row].range.end {
            rows[row].pieces.push(piece);
        } else {
            let mut cursor = piece.line.cursor();
            let mut left = piece.left;
            loop {
                let until = end.min(rows[row].range.end);
                let line = cursor.take_until(until - start);
                rows[row].pieces.push(Piece {
                    line,
                    kind: piece.kind,
                    left,
                    right: if until == end { piece.right } else { 0. },
                    x: 0.,
                });
                if until == end {
                    break;
                }
                left = 0.;
                row += 1;
            }
        }
        if end == rows[row].range.end {
            row += 1
        }
        start = end;
    }
    for row in &mut rows {
        row.line = if row.pieces.len() == 1 && row.pieces[0].kind == 0 {
            row.pieces.pop().unwrap().line
        } else {
            assemble(&p.text[row.range.clone()], style.size, &mut row.pieces)
        };
    }
    Some(rows)
}
