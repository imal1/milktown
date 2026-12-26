//! Insertion points inside a shaped GPUI row. A glyph may cover several
//! graphemes (e.g. "fi") and a single emoji may cover several glyphs.
use gpui::ShapedLine;
use unicode_segmentation::UnicodeSegmentation;

#[derive(Clone)]
pub(super) struct Stops {
    positions: Vec<(usize, f32)>,
    ascending: bool,
}

impl Stops {
    pub(super) fn new(line: &ShapedLine, text: &str) -> Self {
        let mut positions: Vec<_> = text
            .grapheme_indices(true)
            .map(|(i, _)| (i, f32::NAN))
            .collect();
        let end = positions.len();
        let width = f32::from(line.width());
        positions.push((text.len(), width));
        if end == 0 {
            return Self {
                positions,
                ascending: true,
            };
        }

        let mut i = 0;
        let mut ordered = true;
        let mut prev = f32::NEG_INFINITY;
        for g in line.runs.iter().flat_map(|run| run.glyphs.iter()) {
            if g.index >= text.len() {
                continue;
            }
            if g.index < positions[i].0 {
                ordered = false;
                i = positions.partition_point(|p| p.0 <= g.index) - 1;
            }
            while positions[i + 1].0 <= g.index {
                i += 1;
            }
            if positions[i].1.is_nan() {
                let x = f32::from(g.position.x);
                positions[i].1 = x;
                ordered &= x >= prev;
                prev = x;
            }
        }
        if positions[0].1.is_nan() {
            positions[0].1 = 0.;
        }
        // A missing boundary within a ligature shares the glyph's advance.
        // Divide by graphemes, never by UTF-8 bytes.
        if ordered {
            let mut left = 0;
            for right in 1..=end {
                if positions[right].1.is_nan() {
                    continue;
                }
                let x = positions[left].1;
                let dx = (positions[right].1 - x) / (right - left) as f32;
                for (n, p) in positions[left + 1..right].iter_mut().enumerate() {
                    p.1 = x + dx * (n + 1) as f32
                }
                left = right;
            }
        } else {
            // CoreText emits bidirectional runs in visual order. Recover
            // each cluster's visual interval before interpolating its stops.
            let mut visual: Vec<_> = (0..end).filter(|&i| !positions[i].1.is_nan()).collect();
            visual.sort_by(|&a, &b| positions[a].1.total_cmp(&positions[b].1));
            let mut ends = vec![width; end];
            for pair in visual.windows(2) {
                ends[pair[0]] = positions[pair[1]].1
            }
            let mut start = 0;
            while start < end {
                let mut next = start + 1;
                while next < end && positions[next].1.is_nan() {
                    next += 1
                }
                let a = positions[start].1;
                let b = ends[start];
                let rtl = if next < end && positions[next].1 < a {
                    next + 1 == end || positions[next + 1].1 <= b
                } else {
                    text[positions[start].0..positions[next].0].starts_with(
                        |ch: char| matches!(ch as u32, 0x0590..=0x08ff|0xfb1d..=0xfefc),
                    )
                };
                let (x, y) = if rtl { (b, a) } else { (a, b) };
                for (i, p) in positions[start..next].iter_mut().enumerate() {
                    p.1 = x + (y - x) * (i as f32 / (next - start) as f32);
                }
                if next == end {
                    positions[end].1 = y
                }
                start = next;
            }
        }
        Self {
            positions,
            ascending: ordered,
        }
    }

    pub(super) fn x(&self, byte: usize) -> f32 {
        let i = self.positions.partition_point(|p| p.0 <= byte);
        self.positions[i.saturating_sub(1)].1
    }
    pub(super) fn offset(&self, x: f32) -> usize {
        let p = &self.positions;
        if self.ascending {
            let i = p.partition_point(|p| p.1 < x);
            if i == 0 {
                return p[0].0;
            }
            if i == p.len() || x - p[i - 1].1 <= p[i].1 - x {
                return p[i - 1].0;
            }
            p[i].0
        } else {
            p.iter()
                .min_by(|a, b| (a.1 - x).abs().total_cmp(&(b.1 - x).abs()))
                .map_or(0, |p| p.0)
        }
    }
}
