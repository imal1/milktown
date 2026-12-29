use super::*;

impl Typesetter<'_> {
    // Reserve room before wrapping. A fixed label width would turn long
    // line numbers into ellipses at larger zoom levels.
    pub(super) fn markdown_indent(&self, size: f32) -> f32 {
        let text = self.window.text_system();
        let face = text.resolve_font(&font(crate::paint::SYSTEM));
        let digit = ('0'..='9')
            .map(|ch| f32::from(text.layout_width(face, px(size), ch)))
            .fold(0., f32::max);
        let digits = self.doc.lines().ilog10() + 1;
        (18. + (digit * digits as f32).ceil()).max(57.)
    }
}

/// Actual page-space extents of one pair, excluding alignment space.
pub(crate) struct MarkdownPair {
    pub rendered: Range<f32>,
    pub source: Range<f32>,
}

// The two pages are already shaped at their own widths. Move whole runs of
// source lines, preserving wrapping, internal spacing and source offsets.
impl Page {
    pub(crate) fn matches_markdown(&self, engine: &Typesetter, width: f32) -> bool {
        self.flow.media_revision == engine.media.revision && self.matches_layout(engine, width)
    }

    pub(crate) fn align_markdown(
        &mut self,
        source: &mut Page,
        index: &Index,
        stacked: bool,
    ) -> Vec<MarkdownPair> {
        let mut pairs = Vec::new();
        let mut y = self.positions[0].max(source.positions[0]);
        let mut start = 0;
        while start < index.lines.len() {
            let end = self.markdown_end(index, start);
            let (rendered, bottom) = self.place_block(start..end, y);
            // Leave a small gap within a pair and more between pairs.
            // Side by side, skip the margin above the first heading row.
            let source_y = if stacked {
                bottom.max(rendered.end) + 4.
            } else {
                rendered.start
            };
            let (markdown, source_bottom) = source.place_block(start..end, source_y);
            pairs.push(MarkdownPair {
                rendered,
                source: markdown,
            });
            y = if stacked {
                source_bottom + 8.
            } else {
                bottom.max(source_bottom)
            };
            start = end;
        }
        self.height += y - self.flow.offsets[start].2;
        source.height += y - source.flow.offsets[start].2;
        pairs
    }

    fn markdown_end(&self, index: &Index, start: usize) -> usize {
        let quoted = |kind: &Kind| matches!(kind, Kind::Quote | Kind::Alert(_));
        if quoted(&index.lines[start].kind) {
            let mut end = start + 1;
            while end < index.lines.len()
                && (quoted(&index.lines[end].kind) || self.flow.list_markers[end].lazy_quote > 0)
            {
                end += 1;
            }
            return end;
        }
        if index.lines[start].kind != Kind::Item {
            return index.paragraph(start).end;
        }
        // A different bullet or ordered delimiter starts a new list only
        // at the top level. Nesting and continuations follow the writer.
        let delimiter = |line: &Line| {
            line.raw[..line.prefix]
                .trim_start()
                .chars()
                .find(|c| !c.is_ascii_digit())
        };
        let first = delimiter(&index.lines[start]);
        let mut end = start + 1;
        for n in start + 1..index.lines.len() {
            let line = &index.lines[n];
            let marker = &self.flow.list_markers[n];
            if line.kind == Kind::Item && marker.level == 0 && delimiter(line) != first {
                break;
            }
            // Include intervening blanks only when this list continues.
            if line.kind == Kind::Item || marker.continued {
                end = n + 1;
            } else if line.kind != Kind::Empty {
                break;
            }
        }
        end
    }

    // Keep the painted bounds separate from the space reserved by the
    // typesetter. A collapsed blank line reserves space but paints nothing.
    fn place_block(&mut self, lines: Range<usize>, y: f32) -> (Range<f32>, f32) {
        let (row, art, old_y) = self.flow.offsets[lines.start];
        let (end_row, end_art, bottom) = self.flow.offsets[lines.end];
        let dy = y - old_y;
        let rows = &mut self.rows[row..end_row];
        let pictures = &mut self.art[art..end_art];
        for pos in &mut self.positions[lines] {
            *pos += dy;
        }
        let mut painted_end = y;
        for row in &mut *rows {
            row.rect.y += dy;
            if let Some(cell) = &mut row.cell {
                cell.y += dy;
            }
            painted_end = painted_end.max(row.cell.unwrap_or(row.rect).bottom());
        }
        for art in &mut *pictures {
            art.rect.y += dy;
            painted_end = painted_end.max(art.rect.bottom());
        }
        let top = rows
            .first()
            // A header can emit inline artwork before the table border.
            .map(|row| row.cell.unwrap_or(row.rect).y)
            .into_iter()
            .chain(pictures.first().map(|art| art.rect.y))
            .reduce(f32::min)
            .unwrap_or(y);
        (top..painted_end, bottom + dy)
    }
}
