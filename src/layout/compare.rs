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

// The two pages are already shaped at their own widths. Move whole runs of
// source lines, preserving wrapping, internal spacing and source offsets.
impl Page {
    pub(crate) fn align_markdown(&mut self, source: &mut Page, index: &Index) {
        let mut y = self.positions[0].max(source.positions[0]);
        let mut start = 0;
        while start < index.lines.len() {
            let end = index.paragraph(start).end;
            let (top, bottom) = self.place_block(start..end, y);
            // Headings may have a theme-specific margin above their first row.
            let (_, source_bottom) = source.place_block(start..end, top);
            y = bottom.max(source_bottom);
            start = end;
        }
        self.height += y - self.flow.offsets[start].2;
        source.height += y - source.flow.offsets[start].2;
    }

    fn place_block(&mut self, lines: Range<usize>, y: f32) -> (f32, f32) {
        let (row, art, old_y) = self.flow.offsets[lines.start];
        let (end_row, end_art, bottom) = self.flow.offsets[lines.end];
        let dy = y - old_y;
        let rows = &mut self.rows[row..end_row];
        let pictures = &mut self.art[art..end_art];
        for pos in &mut self.positions[lines] {
            *pos += dy;
        }
        for row in &mut *rows {
            row.rect.y += dy;
            if let Some(cell) = &mut row.cell {
                cell.y += dy;
            }
        }
        for art in &mut *pictures {
            art.rect.y += dy;
        }
        let top = rows
            .first()
            .map(|row| row.rect.y)
            .into_iter()
            .chain(pictures.first().map(|art| art.rect.y))
            .reduce(f32::min)
            .unwrap_or(y);
        (top, bottom + dy)
    }
}
