mod caret;
mod compare;
mod inline;
use crate::{
    document::Document,
    markdown::*,
    media::{Media, Resource},
    paint::{Brush, Rect},
    settings::Prefs,
    table::{self, Align},
    theme::{Theme, mix},
};
pub(crate) use compare::MarkdownPair;
use gpui::{
    FontStyle, FontWeight, RenderImage, ShapedLine, StrikethroughStyle, TextRun, UnderlineStyle,
    Window, font, px, rgb,
};
use std::{ops::Range, path::Path, sync::Arc};

pub(crate) fn is_block_separator(lines: &[Line], n: usize) -> bool {
    n > 0 && n + 1 < lines.len() && lines[n].kind == Kind::Empty && lines[n - 1].kind != Kind::Empty
}

#[derive(Clone)]
pub struct Row {
    pub rect: Rect,
    pub line: Arc<ShapedLine>,
    pub projection: Projection,
    pub base: usize,
    pub logical: usize,
    optical_offset: f32,
    pieces: Option<Arc<[inline::Piece]>>,
    stops: std::sync::OnceLock<Arc<caret::Stops>>,
    cell: Option<Rect>,
}
impl Row {
    pub fn range(&self) -> Range<usize> {
        self.base + self.projection.range.start..self.base + self.projection.range.end
    }
    fn stops(&self) -> &caret::Stops {
        self.stops
            .get_or_init(|| Arc::new(caret::Stops::new(&self.line, &self.projection.text)))
    }
    pub fn x_at(&self, p: usize) -> f32 {
        self.rect.x
            + self
                .stops()
                .x(self.projection.visible_at(p.saturating_sub(self.base)))
    }
    fn distance_x(&self, x: f32) -> f32 {
        let r = self.cell.unwrap_or(self.rect);
        (r.x - x).max(x - r.right()).max(0.)
    }
    pub fn offset(&self, x: f32) -> usize {
        let n = self.stops().offset(x - self.rect.x);
        if n == self.projection.text.len()
            && let Some(last) = self.projection.spans.last()
            && last.flags & (BREAK | SYNTAX) == BREAK
        {
            return self.base + last.src.start;
        }
        self.base + self.projection.source_at(n)
    }
}
pub enum Picture {
    Panel(u32, u32, f32),
    Fill(u32),
    Text(String, u32, f32, bool),
    Gutter(String, u32, f32),
    Symbol(&'static str, u32),
    Inline(Box<ShapedLine>),
    Bitmap(Arc<RenderImage>),
    Check(bool, u32),
    Bullet {
        color: u32,
        ring: bool,
        square: bool,
    },
}
pub struct Art {
    pub rect: Rect,
    pub pic: Picture,
    pub action: Option<String>,
}
struct MissingCells {
    rect: Rect,
    row: usize,
    end: usize,
    start: usize,
    widths: Arc<[f32]>,
}
impl MissingCells {
    fn column(&self, x: f32) -> Option<usize> {
        let mut offset = x - self.rect.x;
        if offset < 0. {
            return None;
        }
        for col in self.start..self.widths.len() {
            offset -= self.widths[col];
            if offset <= 0. {
                return Some(col);
            }
        }
        None
    }
}
#[derive(Default)]
pub struct Page {
    pub math: math::Equations,
    pub preview: Option<Resource>,
    pub clips: Vec<(crate::player::Clip, Rect)>,
    pub rows: Vec<Row>,
    pub art: Vec<Art>,
    pub height: f32,
    pub width: f32,
    pub positions: Vec<f32>,
    pub wide: f32,
    pub active_table: Option<(Rect, Vec<f32>)>,
    missing_cells: Vec<MissingCells>,
    blank: Option<Arc<ShapedLine>>,
    pub first_x: f32,
    upstream: Option<usize>,
    flow: Flow,
}
// Row boundaries are recorded in source order. An edit, the two caret lines,
// and media blocks are measured again. Other rows keep their shaped glyphs.
#[derive(Default)]
struct Flow {
    generation: u64,
    active: usize,
    cursor: usize,
    collapsed: bool,
    missing_cell: Option<usize>,
    media_revision: u64,
    path: Option<std::path::PathBuf>,
    paragraph: Range<usize>,
    offsets: Vec<(usize, usize, f32)>,
    list_markers: Vec<lists::Marker>,
    style: Option<(Theme, Prefs, Modes)>,
}
struct Previous {
    flow: Flow,
    count: usize,
    rows: std::vec::IntoIter<Row>,
    art: std::vec::IntoIter<Art>,
    row: usize,
    picture: usize,
}
impl Page {
    pub(crate) fn matches_layout(&self, engine: &Typesetter, width: f32) -> bool {
        self.width == width
            && self
                .flow
                .style
                .as_ref()
                .is_some_and(|(theme, prefs, mode)| {
                    theme == engine.theme && prefs == engine.prefs && *mode == engine.mode
                })
    }
    // A movement within a rendered run can reuse every glyph. Crossing
    // visible syntax, a list marker or a line boundary still needs reflow.
    fn movement_only(&self, engine: &Typesetter) -> bool {
        let d = engine.doc;
        let old = &self.flow;
        if old.generation != d.index.generation
            || old.media_revision != engine.media.revision
            || old.path.as_deref() != engine.path
            || old.missing_cell != d.missing_cell
            || old.collapsed != d.sel.empty()
            || d.readonly
            || old.active != d.line(d.cursor())
        {
            return false;
        }
        if engine.mode.source || old.cursor == d.cursor() {
            return true;
        }
        let l = &d.index.lines[old.active];
        if old.cursor.min(d.cursor()) < l.start + l.prefix.max(old.list_markers[old.active].strip)
            || l.raw.ends_with('\\') && (d.cursor() == l.end() || old.cursor == l.end())
        {
            return false;
        }
        !old.collapsed
            || l.marks.iter().all(|m| {
                let r = m.ranges(l).0;
                (r.start <= old.cursor && old.cursor <= r.end)
                    == (r.start <= d.cursor() && d.cursor() <= r.end)
            })
    }
}
impl Previous {
    fn take(page: Page) -> Option<Self> {
        Some(Self {
            flow: page.flow,
            count: page.positions.len(),
            rows: page.rows.into_iter(),
            art: page.art.into_iter(),
            row: 0,
            picture: 0,
        })
    }
    fn line(&mut self, out: &mut Page, engine: &Typesetter, n: usize, y: f32) -> Option<f32> {
        let index = &engine.doc.index;
        let old = index.previous_line(self.flow.generation, self.count, n)?;
        if old == self.flow.active
            || n == out.flow.active
            || self.flow.list_markers[old] != out.flow.list_markers[n]
            || (old > 0
                && n > 0
                && self.flow.list_markers[old - 1].level != out.flow.list_markers[n - 1].level)
        {
            return None;
        }
        if self.flow.paragraph.contains(&old) || out.flow.paragraph.contains(&n) {
            return None;
        }
        let line = &index.lines[n];
        if !engine.mode.source {
            if line.kind == Kind::Plain
                && !engine.prefs.on("preserve")
                && index
                    .lines
                    .get(n + 1)
                    .is_some_and(|l| l.kind == Kind::Plain)
            {
                return None;
            }
            if line.kind.fenced()
                || line.kind.table()
                || matches!(
                    line.kind,
                    Kind::Image(_) | Kind::Toc | Kind::MathSingle | Kind::Html | Kind::Rule
                )
                || line.marks.iter().any(|m| m.flags & (MATH | IMAGE) != 0)
            {
                return None;
            }
        } else if old != n
            || (line.kind.fenced() || matches!(line.kind, Kind::Html | Kind::MathSingle))
                && (engine.media.syntax_pending()
                    || engine.media.revision != self.flow.media_revision)
        {
            return None;
        }
        let (row, art, old_y) = self.flow.offsets[old];
        let (end_row, end_art, end_y) = self.flow.offsets[old + 1];
        let height = end_y - old_y;
        if row > self.row {
            self.rows.nth(row - self.row - 1);
        }
        if art > self.picture {
            self.art.nth(art - self.picture - 1);
        }
        for mut r in self.rows.by_ref().take(end_row - row) {
            r.logical = n;
            r.base = line.start;
            r.rect.y = y + (r.rect.y - old_y);
            out.wide = out.wide.max(r.rect.right() + 12.);
            out.rows.push(r);
        }
        for mut a in self.art.by_ref().take(end_art - art) {
            a.rect.y = y + (a.rect.y - old_y);
            if matches!(a.pic, Picture::Check(..))
                && let Some(bit) = line.list().and_then(|v| v.task)
            {
                a.action = Some(format!("check:{}", line.start + bit));
            }
            out.art.push(a)
        }
        self.row = end_row;
        self.picture = end_art;
        Some(y + height)
    }
}

#[derive(Clone, Copy, Default, PartialEq)]
pub struct Modes {
    pub source: bool,
    pub focus: bool,
    pub writer: bool,
    pub zoom: f32,
    pub field: bool,
}
#[derive(Clone, Copy)]
struct Style<'a> {
    face: &'a str,
    size: f32,
    line: f32,
    color: u32,
    bold: bool,
    faded: bool,
}
pub struct Typesetter<'a> {
    pub window: &'a Window,
    pub doc: &'a Document,
    pub theme: &'a Theme,
    pub prefs: &'a Prefs,
    pub mode: Modes,
    pub media: &'a mut Media,
    pub path: Option<&'a Path>,
}
fn token_color(n: u32, dark: bool, default: u32) -> u32 {
    let light = [
        default, 0x770088, 0xaa1111, 0x116644, 0xaa5500, 0x0000ff, 0x227777, 0x117700, 0x222222,
    ];
    let night = [
        default, 0xc586c0, 0x9cdcfe, 0xb5cea8, 0xd7ba7d, 0x79906c, 0xce9178, 0x4ec9b0, 0xdcdcaa,
    ];
    if dark { night } else { light }
        .get(n as usize)
        .copied()
        .unwrap_or(default)
}
fn shape(window: &Window, p: &Projection, style: Style, t: &Theme) -> ShapedLine {
    let mut runs = Vec::with_capacity(p.spans.len());
    for sp in &p.spans {
        if sp.show.is_empty() {
            continue;
        }
        let f = sp.flags;
        let family = if f & INLINE_CODE != 0 {
            if t.inline_face.is_empty() {
                &t.code
            } else {
                &t.inline_face
            }
        } else if f & MATH != 0 {
            "Times New Roman"
        } else {
            style.face
        };
        let requested = match (family, style.bold || f & BOLD != 0) {
            ("Merriweather", false) => "Merriweather Light",
            ("Lato", true) => "Lato Black",
            ("Lato", false) => "Lato Light",
            _ => family,
        };
        let mut face = font(requested.to_string());
        if style.bold || f & BOLD != 0 {
            face.weight = if family == "Lato" {
                FontWeight::BLACK
            } else {
                FontWeight::BOLD
            }
        } else if matches!(family, "Merriweather" | "Lato") {
            face.weight = FontWeight::LIGHT
        }
        if f & (ITALIC | MATH) != 0 {
            face.style = FontStyle::Italic
        }
        let mut color = if f & (SYNTAX | COMMENT) != 0 {
            t.muted
        } else if f & INLINE_CODE != 0
            && let Some(c) = t.inline_code.fg
        {
            c
        } else if f & MARK != 0
            && let Some(c) = t.highlight.fg
        {
            c
        } else if f & (LINK | FOOT) != 0 {
            t.accent
        } else {
            token_color(f / TOKEN, t.dark, style.color)
        };
        if style.faded {
            color = mix(color, t.bg, 0.64)
        }
        runs.push(TextRun {
            len: sp.show.len(),
            font: face,
            color: rgb(color).into(),
            background_color: None,
            underline: (f & UNDER != 0 || (f & LINK != 0 && t.link_underline)).then(|| {
                UnderlineStyle {
                    thickness: px(1.),
                    color: Some(rgb(color).into()),
                    wavy: false,
                }
            }),
            strikethrough: (f & STRIKE != 0).then(|| StrikethroughStyle {
                thickness: px(1.),
                color: Some(rgb(color).into()),
            }),
        })
    }
    window
        .text_system()
        .shape_line(p.text.clone().into(), px(style.size), &runs, None)
}
/// Change glyph positions, not source text. GPUI then uses the same adjusted
/// positions for painting, range underlines, mouse input and IME geometry.
fn justify(line: &mut ShapedLine, p: &Projection, width: f32) {
    use unicode_segmentation::UnicodeSegmentation;
    let raw = p.text.trim_end_matches([' ', '\t']);
    if raw.is_empty()
        || p.spans.iter().any(|span| span.flags & ATTACHMENT != 0)
        || !line
            .runs
            .iter()
            .flat_map(|run| run.glyphs.iter().map(|g| g.index))
            .is_sorted()
    {
        return;
    }
    let remaining = width - f32::from(line.x_for_index(raw.len()));
    if remaining <= 0. || remaining > width * 0.25 {
        return;
    }
    let mut gaps: Vec<_> = raw.match_indices(' ').map(|(i, _)| i + 1).collect();
    if gaps.is_empty() {
        let is_cjk = |c: char| matches!(c as u32,0x3040..=0x30ff|0x3400..=0x9fff|0xac00..=0xd7a3|0xf900..=0xfaff|0x20000..=0x323af);
        let mut last = false;
        for (i, word) in raw.grapheme_indices(true) {
            let cjk = word.starts_with(is_cjk);
            if last && cjk {
                gaps.push(i);
            }
            last = cjk;
        }
    }
    if gaps.is_empty() || remaining > gaps.len() as f32 * f32::from(line.font_size) {
        return;
    }
    let mut gap = 0;
    let runs = line
        .runs
        .iter()
        .map(|run| gpui::ShapedRun {
            font_id: run.font_id,
            glyphs: run
                .glyphs
                .iter()
                .cloned()
                .map(|mut glyph| {
                    while gap < gaps.len() && glyph.index >= gaps[gap] {
                        gap += 1;
                    }
                    glyph.position.x += px(remaining * gap as f32 / gaps.len() as f32);
                    glyph
                })
                .collect(),
        })
        .collect();
    **line = Arc::new(gpui::LineLayout {
        runs,
        font_size: line.font_size,
        len: line.len(),
        width: line.width() + px(remaining),
        ascent: line.ascent,
        descent: line.descent,
    });
}
fn wrap(p: &Projection, line: &ShapedLine, width: f32, indent: f32) -> Vec<Range<usize>> {
    let mut hard = p
        .spans
        .iter()
        .filter(|s| s.flags & BREAK != 0)
        .map(|s| s.show.end)
        .peekable();
    if (f32::from(line.width()) + indent <= width && hard.peek().is_none()) || p.text.is_empty() {
        return std::iter::once(0..p.text.len()).collect();
    }
    // A CoreText glyph index can be only one component of a ZWJ sequence
    // or a decomposed character. Break on extended grapheme boundaries.
    use unicode_segmentation::UnicodeSegmentation;
    let mut edges = p
        .text
        .grapheme_indices(true)
        .map(|(i, _)| i)
        .collect::<Vec<_>>();
    edges.push(p.text.len());
    // GPUI's single-position helpers walk the glyphs from the beginning.
    // Index longer shaped paragraphs once for all their visual lines. For
    // bidirectional runs retain the renderer's visual ordering semantics.
    let lookup = (edges.len() > 512)
        .then(|| {
            line.runs
                .iter()
                .flat_map(|run| run.glyphs.iter())
                .map(|g| (g.index, f32::from(g.position.x)))
                .collect::<Vec<_>>()
        })
        .filter(|v| v.windows(2).all(|a| a[0].0 <= a[1].0 && a[0].1 <= a[1].1));
    let x_for_index = |index: usize| {
        if let Some(glyphs) = &lookup {
            let i = glyphs.partition_point(|g| g.0 < index);
            return glyphs.get(i).map_or(f32::from(line.width()), |g| g.1);
        }
        f32::from(line.x_for_index(index))
    };
    let closest = |x: f32| {
        if let Some(glyphs) = &lookup {
            let i = glyphs.partition_point(|g| g.1 < x);
            let Some(&(at, right)) = glyphs.get(i) else {
                return p.text.len();
            };
            let (before, left) = if i == 0 { (0, 0.) } else { glyphs[i - 1] };
            return if right - x < x - left { at } else { before };
        }
        line.closest_index_for_x(px(x))
    };
    let mut parts = Vec::new();
    let mut start = 0;
    while start < p.text.len() {
        let left = x_for_index(start);
        let max = left + (width - if start == 0 { indent } else { 0. }).max(12.);
        let index = closest(max);
        let first = edges.partition_point(|&i| i <= start);
        let mut last = edges
            .partition_point(|&i| i <= index)
            .saturating_sub(1)
            .max(first);
        while last > first && x_for_index(edges[last]) > max {
            last -= 1
        }
        if edges[last] < p.text.len() {
            let break_after = |k: usize| {
                let c = p.text[edges[k - 1]..].chars().next().unwrap();
                c.is_whitespace() || c == '-' || (c as u32 >= 0x2e80 && !"「【（『《“‘".contains(c))
            };
            if let Some(k) = (first..=last).rev().find(|&k| break_after(k)) {
                last = k
            }
            while edges[last] < p.text.len()
                && p.text[edges[last]..].starts_with([
                    '，', '。', '！', '、', '？', '：', '；', ')', ']', '）', '】', '」', '》',
                    '”', '’',
                ])
            {
                last += 1
            }
        }
        let mut end = edges[last];
        let next = p.spans.partition_point(|s| s.show.end <= end);
        if let Some(span) = p
            .spans
            .get(next)
            .filter(|s| s.flags & (ATTACHMENT | SWAP) != 0 && s.show.start < end)
        {
            end = if span.show.start > start {
                span.show.start
            } else {
                span.show.end
            };
        }
        if let Some(&after) = hard.peek()
            && after <= end
        {
            hard.next();
            parts.push(start..after);
            start = after;
            if start == p.text.len() {
                parts.push(start..start)
            }
        } else {
            parts.push(start..end);
            start = end;
        }
    }
    parts
}
impl Page {
    fn artwork(&mut self, rect: Rect, pic: Picture, action: Option<String>) {
        self.art.push(Art { rect, pic, action })
    }
    fn add(&mut self, rect: Rect, pic: Picture) {
        self.artwork(rect, pic, None)
    }
    pub(crate) fn content_position(&self, doc: &Document, p: usize) -> usize {
        let pos = doc.content_position(p);
        let n = doc.line(p);
        if self.flow.generation == doc.index.generation
            && let Some(marker) = self.flow.list_markers.get(n).filter(|m| m.continued)
        {
            return pos.max(doc.index.lines[n].start + marker.strip);
        }
        pos
    }
    // A soft line's structural indent is hidden together with its newline.
    // The delete range is still in original source coordinates (including CRLF).
    pub(crate) fn join_continuation(&self, doc: &Document, forward: bool) -> Option<Range<usize>> {
        if !doc.sel.empty() || self.flow.generation != doc.index.generation {
            return None;
        }
        let n = doc.line(doc.cursor()) + usize::from(forward);
        let after = doc.index.lines.get(n)?;
        let before = doc.index.lines.get(n.checked_sub(1)?)?;
        let carry = self.flow.list_markers.get(n)?;
        if !carry.continued || before.kind == Kind::Empty || before.content().is_empty() {
            return None;
        }
        let boundary = after.start + carry.strip.max(after.prefix);
        let cursor = if forward { before.end() } else { boundary };
        (doc.cursor() == cursor).then(|| before.end()..boundary)
    }
    pub fn row_at(&self, p: usize) -> Option<&Row> {
        let ix = self
            .rows
            .partition_point(|r| r.base + r.projection.range.start <= p);
        if self.upstream == Some(p)
            && ix >= 2
            && self.rows[ix - 1].range().start == p
            && self.rows[ix - 2].range().end == p
        {
            return self.rows.get(ix - 2);
        }
        self.rows.get(ix.saturating_sub(1))
    }
    pub fn caret(&self, p: usize) -> Rect {
        if let Some(r) = self.row_at(p) {
            Rect::new(r.x_at(p), r.rect.y, 1.7, r.rect.h)
        } else {
            Rect::new(self.first_x, 0., 1.7, 22.)
        }
    }
    pub(crate) fn missing_hit(&self, x: f32, y: f32) -> Option<(usize, usize)> {
        let gap = self.missing_cells.iter().find(|g| g.rect.contains(x, y))?;
        Some((gap.end, gap.column(x)?))
    }
    pub(crate) fn missing_in_row(&self, row: usize, x: f32) -> Option<(usize, usize)> {
        let gap = self.missing_cells.iter().find(|g| g.row == row)?;
        Some((gap.end, gap.column(x)?))
    }
    pub fn hit(&self, x: f32, y: f32) -> usize {
        self.hit_position(x, y).0
    }
    pub(crate) fn hit_position(&self, x: f32, y: f32) -> (usize, bool) {
        if self.rows.is_empty() {
            return (0, false);
        }
        let n = self
            .positions
            .partition_point(|&p| p <= y)
            .saturating_sub(1);
        let mut start = self.rows.partition_point(|r| r.logical < n);
        if start > 0 {
            let prev = self.rows[start - 1].logical;
            start = self.rows.partition_point(|r| r.logical < prev);
        }
        let mut end = self.rows.partition_point(|r| r.logical <= n);
        if end < self.rows.len() {
            let next = self.rows[end].logical;
            end = self.rows.partition_point(|r| r.logical <= next);
        }
        let subset = if end > start {
            &self.rows[start..end]
        } else {
            &self.rows[..]
        };
        let mut distance = f32::INFINITY;
        let mut nearest = &subset[0];
        for r in subset {
            let dy = (r.rect.y - y).max(y - r.rect.bottom()).max(0.);
            let dx = r.distance_x(x);
            let dist = if let Some(cell) = r.cell {
                let outside = (cell.y - y).max(y - cell.bottom()).max(0.);
                outside * 1000000. + dx * 1000. + dy
            } else {
                dy * 10000. + dx
            };
            if dist < distance {
                distance = dist;
                nearest = r
            }
        }
        let p = nearest.offset(x);
        (p, p == nearest.range().end)
    }
    pub(crate) fn vertical(&self, p: usize, x: f32, down: bool) -> (usize, bool) {
        let Some(row) = self.row_at(p) else {
            return (p, false);
        };
        let target = if down {
            row.rect.bottom() + 1.
        } else {
            row.rect.y - 1.
        };
        // Only the current source line and the neighbouring visible line
        // can be targets. Include all cells when either is a table row.
        let mut start = self.rows.partition_point(|r| r.logical < row.logical);
        let mut end = self.rows.partition_point(|r| r.logical <= row.logical);
        if down && end < self.rows.len() {
            let next = self.rows[end].logical;
            end = self.rows.partition_point(|r| r.logical <= next);
        } else if !down && start > 0 {
            let prev = self.rows[start - 1].logical;
            start = self.rows.partition_point(|r| r.logical < prev);
        }
        let mut best = (f32::INFINITY, p, self.upstream == Some(p));
        for r in &self.rows[start..end] {
            if down && r.rect.y < row.rect.bottom() - 0.01
                || !down && r.rect.bottom() > row.rect.y + 0.01
            {
                continue;
            }
            let dist = (r.rect.y - target).max(target - r.rect.bottom()).max(0.) * 10000.
                + r.distance_x(x);
            if dist < best.0 {
                let hit = r.offset(x);
                best = (dist, hit, hit == r.range().end);
            }
        }
        (best.1, best.2)
    }
    pub fn selected_rects(&self, range: Range<usize>) -> Vec<Rect> {
        if range.is_empty() {
            return vec![self.caret(range.start)];
        }
        let mut rects = Vec::new();
        for row in self
            .rows
            .iter()
            .skip_while(|r| r.range().end < range.start)
            .take_while(|r| r.range().start <= range.end)
        {
            let x = row.x_at(range.start);
            let end = row.x_at(range.end);
            rects.push(Rect::new(
                x.min(end),
                row.rect.y,
                (end - x).abs().max(1.),
                row.rect.h,
            ));
        }
        rects
    }
    fn rich_text(
        &mut self,
        engine: &mut Typesetter,
        p: Projection,
        n: usize,
        area: Rect,
        style: Style,
        align: Align,
    ) -> f32 {
        if !p
            .spans
            .iter()
            .any(|s| s.flags & (SUP | SUB | MATH | IMAGE) != 0)
        {
            return self.text(engine, p, n, area, style, align);
        }
        let base = engine.doc.index.lines[n].start;
        let t = engine.theme;
        let window = engine.window;
        let caret = engine.doc.cursor();
        let mut figures = Vec::new();
        let mut adjusted = Projection {
            range: p.range.clone(),
            ..Default::default()
        };
        let space = Projection::raw("\u{2009}", 0..3, 0);
        let advance = f32::from(shape(window, &space, style, t).width()).max(0.5);
        for span in &p.spans {
            let start = adjusted.text.len();
            let value = &p.text[span.show.clone()];
            let at = base + span.src.start;
            let line = &engine.doc.index.lines[engine.doc.line(at)];
            let flags = span.flags & (SUP | SUB | MATH | IMAGE);
            let mark = if flags == 0 {
                None
            } else {
                let local = at - line.start;
                let end = line.marks.partition_point(|m| m.outer.start <= local);
                line.marks[..end]
                    .iter()
                    .rev()
                    .find(|m| m.flags & flags != 0 && m.outer.contains(&local))
            };
            let mut flags = span.flags;
            let mut figure = None;
            if let Some(m) = mark {
                let outer = m.ranges(line).0;
                let active = !engine.doc.readonly
                    && engine.doc.sel.empty()
                    && outer.start <= caret
                    && caret <= outer.end;
                if active && flags & MATH != 0 && engine.prefs.on("mathPreview") {
                    let value = self.math.inline(engine.doc.line(at), &m.value);
                    if !value.trim().is_empty() {
                        self.preview = Some(engine.media.request(
                            "inline",
                            &value,
                            engine.path,
                            None,
                            area.w.clamp(180., 520.),
                            t,
                            false,
                        ))
                    }
                }
                if !active {
                    if flags & (MATH | IMAGE) != 0 {
                        let math = flags & MATH != 0;
                        let data = if math && m.value.is_empty() {
                            &line.raw[m.inner.clone()]
                        } else {
                            &m.value
                        };
                        let formatted;
                        let data = if math {
                            formatted = self.math.inline(engine.doc.line(at), data);
                            formatted.as_ref()
                        } else {
                            data
                        };
                        let root = if math {
                            None
                        } else {
                            crate::storage::image_root(
                                engine.doc.index.lines.iter().map(|line| line.raw.as_str()),
                                engine.path,
                            )
                        };
                        if let Resource::Ready {
                            image,
                            width,
                            height,
                        } = engine.media.request(
                            if math { "inline" } else { "image" },
                            data,
                            engine.path,
                            root.as_deref(),
                            area.w,
                            t,
                            engine.prefs.on("online"),
                        ) {
                            let scale = if math { style.size / t.size } else { 1. };
                            let (w, h) = if math {
                                let w = (width * scale).min(area.w);
                                (w, height * w / width.max(1.))
                            } else {
                                image_size(
                                    &line.raw[m.outer.clone()],
                                    (width, height),
                                    area.w.min(style.size * 12.),
                                )
                            };
                            figure = Some((Picture::Bitmap(image), w, h, 0.));
                        }
                    } else if flags & (SUP | SUB) != 0 {
                        let size = style.size * 0.77;
                        let run = Projection::raw(value, 0..value.len(), 0);
                        let text = shape(
                            window,
                            &run,
                            Style {
                                size,
                                color: if flags & FOOT != 0 {
                                    t.accent
                                } else {
                                    style.color
                                },
                                ..style
                            },
                            t,
                        );
                        let width = f32::from(text.width());
                        figure = Some((
                            Picture::Inline(Box::new(text)),
                            width,
                            size * 1.2,
                            style.size * if flags & SUP != 0 { -0.32 } else { 0.22 },
                        ));
                    }
                }
            }
            if let Some((picture, width, height, offset)) = figure {
                let spaces = (width / advance).ceil().clamp(1., 4096.) as usize;
                adjusted
                    .text
                    .extend(std::iter::repeat_n('\u{2009}', spaces));
                flags = ATTACHMENT;
                figures.push((span.src.clone(), picture, width, height, offset));
            } else {
                adjusted.text.push_str(value)
            }
            adjusted.spans.push(Span {
                src: span.src.clone(),
                show: start..adjusted.text.len(),
                flags,
            })
        }
        let start = self.rows.len();
        let mut bottom = self.text(engine, adjusted, n, area, style, align);
        let mut dy = 0.;
        // Wrapping never divides an attachment. Rows and pending figures
        // are both in source order, so each is visited exactly once.
        let mut index = 0;
        let mut figures = figures.into_iter().peekable();
        for row in &mut self.rows[start..] {
            let count = row
                .projection
                .spans
                .iter()
                .filter(|s| s.flags & ATTACHMENT != 0)
                .count();
            let first = self.art.len();
            let mut height = row.rect.h;
            for _ in 0..count {
                let Some((src, pic, w, h, offset)) = figures.next() else {
                    break;
                };
                let x = row.x_at(row.base + src.start);
                self.art.push(Art {
                    rect: Rect::new(x, offset, w, h),
                    pic,
                    action: None,
                });
                height = height.max(h + 1.);
                index += 1;
            }
            row.rect.y += dy;
            dy += height - row.rect.h;
            row.rect.h = height;
            for fig in &mut self.art[first..] {
                fig.rect.y += row.rect.y + (height - fig.rect.h) * 0.5
            }
        }
        debug_assert!(
            figures.peek().is_none(),
            "unplaced inline image after {index} attachments"
        );
        bottom += dy;
        bottom
    }
    fn text(
        &mut self,
        engine: &Typesetter,
        p: Projection,
        n: usize,
        area: Rect,
        style: Style,
        align: Align,
    ) -> f32 {
        let mut top = area.y;
        let t = engine.theme;
        let lines = &engine.doc.index.lines;
        let indent = if !engine.mode.field
            && !engine.mode.source
            && lines[n].kind == Kind::Plain
            && !self
                .flow
                .list_markers
                .get(n)
                .is_some_and(|m| m.continued || m.lazy_quote > 0)
            && (n == 0 || lines[n - 1].kind != Kind::Plain)
            && engine.prefs.on("firstIndent")
        {
            (2. * style.size).min(area.w * 0.3)
        } else {
            0.
        };
        let base = engine.doc.index.lines[n].start;
        let mut emit = |extra: f32,
                        span: Projection,
                        line: ShapedLine,
                        pieces: Option<Arc<[inline::Piece]>>| {
            let measured = f32::from(line.width());
            let diff = (area.w - measured).max(0.);
            let x = area.x
                + extra
                + match align {
                    Align::Left => 0.,
                    Align::Right => diff,
                    Align::Center => diff / 2.,
                };
            let rect = Rect::new(x, top, measured.max(1.), style.line);
            self.wide = self.wide.max(rect.right() + 12.);
            self.rows.push(Row {
                rect,
                base,
                line: Arc::new(line),
                pieces,
                projection: span,
                logical: n,
                stops: Default::default(),
                optical_offset: if style.face == "Courier" { 0.5 } else { 0. },
                cell: None,
            });
            top += style.line;
        };
        let justify_row = |part: &Projection, end: usize| {
            t.justify
                && !engine.mode.field
                && !engine.mode.source
                && lines[n].kind == Kind::Plain
                && end < p.text.len()
                && part.spans.last().is_none_or(|s| s.flags & BREAK == 0)
        };
        if let Some(rows) = inline::layout(engine.window, &p, style, t, area.w, indent) {
            for mut row in rows {
                let extra = if row.range.start == 0 { indent } else { 0. };
                let part = p.part(row.range.clone());
                if justify_row(&part, row.range.end) {
                    justify(&mut row.line, &part, area.w - extra);
                    row.sync_positions();
                }
                emit(
                    extra,
                    part,
                    row.line,
                    (!row.pieces.is_empty()).then(|| row.pieces.into()),
                );
            }
            return top;
        }
        let whole = shape(engine.window, &p, style, t);
        let breaks = wrap(&p, &whole, area.w, indent);
        if breaks.len() == 1 {
            emit(indent, p, whole, None)
        } else {
            let mut cursor = (p.text.len() > 1024
                && whole.len() == p.text.len()
                && whole
                    .runs
                    .iter()
                    .flat_map(|r| r.glyphs.iter())
                    .map(|g| g.index)
                    .is_sorted())
            .then(|| whole.cursor());
            for range in breaks {
                let extra = if range.start == 0 { indent } else { 0. };
                let end = range.end;
                let part = p.part(range);
                let mut line = if let Some(c) = &mut cursor {
                    c.take_until(end)
                } else {
                    shape(engine.window, &part, style, t)
                };
                if justify_row(&part, end) {
                    justify(&mut line, &part, area.w - extra);
                }
                emit(extra, part, line, None)
            }
        }
        top
    }
    pub fn field(
        window: &Window,
        doc: &Document,
        t: &Theme,
        prefs: &Prefs,
        width: f32,
        pt: f32,
        mono: bool,
    ) -> Self {
        let mut page = Self::default();
        let mut y = 0.;
        let mut m = Media::default();
        let e = Typesetter {
            window,
            doc,
            theme: t,
            prefs,
            mode: Modes {
                field: true,
                ..Default::default()
            },
            media: &mut m,
            path: None,
        };
        for (i, l) in doc.index.lines.iter().enumerate() {
            page.positions.push(y);
            y = page.text(
                &e,
                Projection::raw(&l.raw, 0..l.raw.len(), 0),
                i,
                Rect::new(0., y, 1_000_000., pt * 1.5),
                Style {
                    face: if mono {
                        t.fence_face()
                    } else {
                        ".SystemUIFont"
                    },
                    size: pt,
                    line: pt * 1.55,
                    color: t.fg,
                    bold: false,
                    faded: false,
                },
                Align::Left,
            )
        }
        page.height = y;
        page.width = width;
        page
    }
}

fn unbreakable_width(p: &Projection, line: &ShapedLine, size: f32, t: &Theme) -> f32 {
    let text = &p.text;
    if text.is_empty() {
        return 0.;
    }
    let trailing_punct = |s: &str| {
        s.starts_with([
            '，', '。', '！', '、', '？', '：', '；', ')', ']', '）', '】', '」', '》', '”', '’',
        ])
    };
    let can_break_after = |c: char| {
        c.is_whitespace() || c == '-' || (c as u32 >= 0x2e80 && !"「【（『《“‘".contains(c))
    };
    let mut hard = p
        .spans
        .iter()
        .filter(|s| s.flags & BREAK != 0)
        .map(|s| s.show.end)
        .peekable();
    let mut segments: Vec<Range<usize>> = Vec::new();
    let mut start = 0;
    let mut iter = text.char_indices().peekable();
    while let Some((i, c)) = iter.next() {
        let next = i + c.len_utf8();
        let mut is_break = false;
        while hard.next_if(|&h| h <= next).is_some() {
            is_break = true;
        }
        if !is_break && can_break_after(c) {
            is_break = iter
                .peek()
                .is_none_or(|&(ni, _)| !trailing_punct(&text[ni..]));
        }
        if is_break {
            let trimmed = text[start..next].trim_end();
            if !trimmed.is_empty() {
                segments.push(start..start + trimmed.len());
            }
            start = next;
        }
    }
    if start < text.len() {
        let trimmed = text[start..].trim_end();
        if !trimmed.is_empty() {
            segments.push(start..start + trimmed.len());
        }
    }
    if segments.is_empty() {
        return 0.;
    }
    let width = f32::from(line.width());
    if segments.len() == 1 && segments[0] == (0..text.len()) {
        return width;
    }
    let glyphs: Vec<(usize, f32)> = line
        .runs
        .iter()
        .flat_map(|run| run.glyphs.iter())
        .map(|g| (g.index, f32::from(g.position.x)))
        .collect();
    let ordered = glyphs
        .windows(2)
        .all(|w| w[0].0 <= w[1].0 && w[0].1 <= w[1].1);
    let x_at = |idx: usize| -> f32 {
        if idx == 0 {
            0.
        } else if idx >= text.len() {
            width
        } else if ordered {
            let k = glyphs.partition_point(|g| g.0 < idx);
            glyphs.get(k).map_or(width, |g| g.1)
        } else {
            f32::from(line.x_for_index(idx))
        }
    };
    let span_pad_left = |idx: usize| -> f32 {
        if idx == 0 {
            return 0.;
        }
        let kind_of = |flags: u32| {
            if flags & INLINE_CODE != 0 {
                INLINE_CODE
            } else {
                flags & MARK
            }
        };
        let i = p.spans.partition_point(|s| s.show.end <= idx);
        let Some(cur) = p.spans.get(i).filter(|s| s.show.start == idx) else {
            return 0.;
        };
        let k = kind_of(cur.flags);
        if k == 0 || i > 0 && p.spans[i - 1].show.end == idx && kind_of(p.spans[i - 1].flags) == k {
            return 0.;
        }
        match k {
            INLINE_CODE => t.inline_code.left * size,
            MARK => t.highlight.left * size,
            _ => 0.,
        }
    };
    let mut widest = 0.0f32;
    for seg in segments {
        let s = &text[seg.clone()];
        let lead = s.len() - s.trim_start().len();
        let a = seg.start + lead;
        let b = seg.end;
        if a >= b {
            continue;
        }
        let w = (x_at(b) - x_at(a)).abs() + span_pad_left(a) - span_pad_left(b);
        widest = widest.max(w);
    }
    widest
}

fn table_block(
    e: &mut Typesetter,
    out: &mut Page,
    group: Range<usize>,
    area: Rect,
    normal: Style,
    comparison: bool,
) -> f32 {
    use Picture::*;
    let lines = &e.doc.index.lines;
    let t = e.theme;
    let first = group.start;
    let nw = group
        .clone()
        .map(|n| lines[n].cell_ranges.len())
        .max()
        .unwrap_or(1)
        .max(1);
    // Measure the rendered content, ignoring the temporary markers at the
    // caret. A narrow cell still needs room for selection and its controls.
    let settings = t.table();
    let scale = e.mode.zoom.max(0.5);
    let (pad_x, pad_y) = (settings.padding_x * scale, settings.padding_y * scale);
    let [dx, dy] = settings.padding_shift.map(|v| v * scale);
    let (pad_left, pad_top, bottom_pad) = (pad_x + dx, pad_y + dy, pad_y - dy);
    let styles = [0, 1].map(|i| Style {
        size: settings.size[i] * scale,
        line: settings.line[i] * scale,
        color: settings.colors[i],
        bold: i == 0 && settings.header_bold,
        ..normal
    });
    let mut minimum = (normal.size * 4.).max(70.).max(2. * pad_x + 20.);
    if comparison {
        // No column controls in the read-only preview. Let wide tables fit
        // while keeping space for padding and at least one full-width glyph.
        let glyph = styles[0].size.max(styles[1].size).max(20.);
        minimum = minimum.min((area.w / nw as f32).max(2. * pad_x + glyph));
    }
    let full = area.w.max(nw as f32 * minimum);
    let mut widths = vec![(2. * pad_x).max(2.); nw];
    let mut floors = vec![minimum; nw];
    let features = e.prefs.features();
    for n in group.clone() {
        let l = &lines[n];
        if l.kind == Kind::Delimiter {
            continue;
        }
        for (column, cell) in l.cell_ranges.iter().cloned().enumerate() {
            if cell.is_empty() {
                continue;
            }
            let mut display = project(l, None, cell, features);
            let kind = usize::from(n != first);
            if settings.uppercase[kind] {
                display.transform_case(LetterCase::Upper);
            }
            let line = inline::measure(e.window, &display, styles[kind], t)
                .unwrap_or_else(|| shape(e.window, &display, styles[kind], t));
            let mut left = 0.;
            let mut cell_max = 0.0f32;
            for end in display
                .spans
                .iter()
                .filter(|s| s.flags & BREAK != 0)
                .map(|s| f32::from(line.x_for_index(s.show.end)))
                .chain([f32::from(line.width())])
            {
                cell_max = cell_max.max(end - left);
                widths[column] = widths[column].max((end - left + 2. * pad_x).min(full));
                left = end;
            }
            if cell_max + 2. * pad_x > floors[column] {
                let min_w = (unbreakable_width(&display, &line, styles[kind].size, t) + 2. * pad_x)
                    .ceil()
                    .min(full);
                floors[column] = floors[column].max(min_w);
            }
        }
    }
    let min_fit: f32 = widths.iter().map(|&w| w.max(minimum)).sum();
    if min_fit <= full {
        let mut remaining = full;
        let mut weight = widths.iter().sum::<f32>();
        let mut order: Vec<_> = (0..nw).collect();
        order.sort_unstable_by(|&a, &b| widths[a].total_cmp(&widths[b]));
        for index in order {
            let intrinsic = widths[index];
            let allocated = if weight > intrinsic {
                (remaining * intrinsic / weight).max(minimum)
            } else {
                remaining
            };
            widths[index] = allocated;
            remaining -= allocated;
            weight -= intrinsic;
        }
    } else {
        for (floor, &width) in floors.iter_mut().zip(&widths) {
            *floor = floor.min(width.ceil().max(minimum));
        }
        let floor_sum: f32 = floors.iter().sum();
        if floor_sum > full {
            let budget = (full - nw as f32 * minimum).max(0.);
            let need: f32 = floors.iter().map(|&f| (f - minimum).max(0.)).sum();
            for (width, &floor) in widths.iter_mut().zip(&floors) {
                *width = if need > 0. {
                    minimum + budget * (floor - minimum).max(0.) / need
                } else {
                    minimum
                };
            }
        } else {
            let extra = full - floor_sum;
            let grow: Vec<f32> = widths
                .iter()
                .zip(&floors)
                .map(|(&w, &f)| (w - f).max(0.))
                .collect();
            let grow_sum: f32 = grow.iter().sum();
            for ((width, &floor), &g) in widths.iter_mut().zip(&floors).zip(&grow) {
                *width = floor
                    + if grow_sum > 0. {
                        extra * g / grow_sum
                    } else {
                        extra / nw as f32
                    };
            }
        }
    }
    out.wide = out.wide.max(area.x + full + area.x.min(30.));
    let mut y = area.y;
    let mut shared_widths: Option<Arc<[f32]>> = None;
    let aligns = group
        .clone()
        .find(|&n| matches!(lines[n].kind, Kind::Delimiter))
        .map(|n| {
            let raw = &lines[n].raw;
            lines[n]
                .cell_ranges
                .iter()
                .map(|r| table::align(&raw[r.clone()]))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    for n in group.clone() {
        let l = &lines[n];
        out.positions[n] = y;
        if l.kind == Kind::Delimiter {
            continue;
        }
        let cell_ranges = &l.cell_ranges;
        let pic = out.art.len();
        let row_start = out.rows.len();
        let kind = usize::from(n != first);
        let style = styles[kind];
        let mut max = y + style.line + 2. * pad_y;
        let caret = if !e.doc.readonly && e.doc.sel.empty() && e.doc.line(e.doc.cursor()) == n {
            Some(e.doc.cursor() - l.start)
        } else {
            None
        };
        let mut x = area.x;
        for (i, span) in cell_ranges.iter().enumerate() {
            let w = widths[i];
            let col = Rect::new(x + pad_left, y + pad_top, w - 2. * pad_x, style.line);
            x += w;
            let align = aligns.get(i).copied().unwrap_or(Align::Left);
            if span.is_empty() {
                // A blank cell still has a source offset, hit region, and
                // alignment. It needs no TextRun, glyphs, or line wrapping.
                let left = match align {
                    Align::Left => col.x,
                    Align::Right => col.right(),
                    Align::Center => col.x + col.w * 0.5,
                };
                out.rows.push(Row {
                    rect: Rect::new(left, col.y, 1., col.h),
                    line: out
                        .blank
                        .get_or_insert_with(|| Arc::new(ShapedLine::default()))
                        .clone(),
                    projection: Projection {
                        range: span.clone(),
                        ..Default::default()
                    },
                    base: l.start,
                    logical: n,
                    cell: Some(Rect::new(col.x - pad_left, y, w, 0.)),
                    stops: Default::default(),
                    optical_offset: 0.,
                    pieces: None,
                });
                continue;
            }
            let mut projection = project(l, caret, span.clone(), features);
            if settings.uppercase[kind] {
                projection.transform_case(LetterCase::Upper);
            }
            let first_visual = out.rows.len();
            let bottom = out.rich_text(
                e,
                projection,
                n,
                col,
                style,
                aligns.get(i).copied().unwrap_or(Align::Left),
            );
            for r in &mut out.rows[first_visual..] {
                r.cell = Some(Rect::new(col.x - pad_left, y, w, 0.))
            }
            max = max.max(bottom + bottom_pad);
        }
        if cell_ranges.len() < nw {
            if let Some(i) = e
                .doc
                .missing_cell
                .filter(|&i| caret.is_some() && (cell_ranges.len()..nw).contains(&i))
            {
                let w = widths[i];
                let col_x = x + widths[cell_ranges.len()..i].iter().sum::<f32>();
                let col = Rect::new(col_x + pad_left, y + pad_top, w - 2. * pad_x, style.line);
                let blank = Projection::raw("", l.raw.len()..l.raw.len(), 0);
                let begin = out.rows.len();
                out.text(
                    e,
                    blank,
                    n,
                    col,
                    style,
                    aligns.get(i).copied().unwrap_or(Align::Left),
                );
                for r in &mut out.rows[begin..] {
                    r.cell = Some(Rect::new(col_x, y, w, 0.))
                }
            }
            out.missing_cells.push(MissingCells {
                rect: Rect::new(x, y, area.x + full - x, max - y),
                start: cell_ranges.len(),
                end: l.end(),
                row: n,
                widths: shared_widths
                    .get_or_insert_with(|| Arc::from(widths.as_slice()))
                    .clone(),
            });
        }
        // A thicker collapsed divider adds the excess to this row's top.
        if n == first + 2
            && let Some((h, _)) = settings.horizontal[1]
        {
            max += (h - 1.).max(0.) * scale;
        }
        let fill = if n == first {
            settings.header
        } else if !(n - first).is_multiple_of(2) {
            settings.alternate
        } else {
            settings.normal
        };
        for r in &mut out.rows[row_start..] {
            if let Some(cell) = &mut r.cell {
                cell.h = max - y;
            }
        }
        if fill != t.bg {
            out.art.insert(
                pic,
                Art {
                    rect: Rect::new(area.x, y, full, max - y),
                    pic: Fill(fill),
                    action: None,
                },
            );
        }
        let edge = match n - first {
            0 => 0,
            1 | 2 => 1,
            _ => 2,
        };
        if let Some((h, color)) = settings.horizontal[edge] {
            out.add(Rect::new(area.x, y, full, h * scale), Fill(color));
        }
        y = max;
    }
    if let Some((h, color)) = settings.horizontal[3] {
        let h = h * scale;
        out.add(Rect::new(area.x, y - h, full, h), Fill(color));
    }
    // Grid lines are continuous across row boundaries, even in sparse rows.
    if let Some(border) = settings.rule {
        let w = settings.rule_width * scale;
        let mut x = area.x;
        for width in &widths {
            out.add(Rect::new(x, area.y, w, y - area.y), Fill(border));
            x += *width;
        }
        out.add(Rect::new(x - w, area.y, w, y - area.y), Fill(border));
    }
    if group.contains(&out.flow.active) {
        out.active_table = Some((Rect::new(area.x, area.y, full, y - area.y), widths))
    }
    y + 6.
}
fn source_line(
    index: &Index,
    n: usize,
    cache: &mut (usize, Vec<Projection>),
    media: &mut Media,
) -> Projection {
    let row = &index.lines[n];
    let language = match &row.kind {
        Kind::Code(lang) => Some(lang.as_str()),
        Kind::Meta => Some("yaml"),
        Kind::Math | Kind::MathSingle => Some("latex"),
        Kind::Html | Kind::HtmlStart | Kind::HtmlBody | Kind::HtmlEnd => Some("xml"),
        _ => None,
    };
    if let Some(lang) = language {
        if n < cache.0 || n - cache.0 >= cache.1.len() {
            let mut r = index.group(n);
            if matches!(
                index.lines[r.start].kind,
                Kind::FenceStart(_) | Kind::MathStart
            ) {
                r.start += 1
            }
            if matches!(index.lines[r.end - 1].kind, Kind::FenceEnd | Kind::MathEnd) {
                r.end -= 1
            }
            let block = index.lines[r.clone()]
                .iter()
                .map(|l| l.raw.as_str())
                .collect::<Vec<_>>()
                .join("\n");
            *cache = (r.start, media.highlight(&block, lang).to_vec());
        }
        if let Some(line) = n.checked_sub(cache.0).and_then(|i| cache.1.get_mut(i))
            && line.text == row.raw
        {
            return std::mem::take(line);
        }
    }
    let mut p = Projection::raw(&row.raw, 0..row.raw.len(), 0);
    if row.marks.is_empty() && row.prefix == 0 && row.kind != Kind::Table {
        return p;
    }
    let mut bounds = vec![0, row.prefix, row.raw.len()];
    for m in &row.marks {
        bounds.extend([m.outer.start, m.outer.end, m.inner.start, m.inner.end]);
    }
    if row.kind == Kind::Table {
        for (i, _) in row.raw.match_indices('|') {
            bounds.extend([i, i + 1]);
        }
    }
    bounds.sort_unstable();
    bounds.dedup();
    // Sweep active annotations once. Preserve each source byte, including
    // entities, tabs, emoji names and smart typography substitutions.
    let mut active: Vec<&Decoration> = vec![];
    let mut marks = row.marks.iter().peekable();
    p.spans.clear();
    for pair in bounds.windows(2) {
        let r = pair[0]..pair[1];
        active.retain(|v| v.outer.end > r.start);
        while let Some(m) = marks.next_if(|m| m.outer.start <= r.start) {
            active.push(m)
        }
        let mut flags =
            if r.start < row.prefix || row.kind == Kind::Table && &row.raw[r.clone()] == "|" {
                SYNTAX
            } else {
                0
            };
        for m in &active {
            if !m.inner.contains(&r.start) {
                flags |= SYNTAX;
            } else if m.flags & MATH != 0 {
                flags |= 3 * TOKEN
            } else {
                flags |= m.flags
                    & (BOLD | ITALIC | STRIKE | MARK | UNDER | INLINE_CODE | LINK | FOOT | COMMENT)
            }
        }
        p.spans.push(Span {
            src: r.clone(),
            show: r,
            flags,
        });
    }
    p
}

fn code_block(
    e: &mut Typesetter,
    out: &mut Page,
    group: Range<usize>,
    area: Rect,
    normal: Style,
    active: usize,
) -> f32 {
    use Picture::*;
    let lines = &e.doc.index.lines;
    let t = e.theme;
    let first = group.start;
    let last = group.end - 1;
    let meta = lines[first].kind == Kind::Meta;
    let language = if let Kind::FenceStart(l) = &lines[first].kind {
        l.as_str()
    } else if meta {
        "yaml"
    } else {
        ""
    };
    let fenced = matches!(lines[first].kind, Kind::FenceStart(_));
    let closed = meta
        || matches!(
            lines[last].kind,
            Kind::FenceEnd | Kind::MathEnd | Kind::HtmlEnd
        );
    let begin = first + usize::from(meta || fenced || matches!(lines[first].kind, Kind::MathStart));
    let end =
        (group.end - usize::from(closed && !matches!(lines[last].kind, Kind::HtmlEnd))).max(begin);
    let src = lines[begin..end]
        .iter()
        .map(|l| l.raw.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    let syntax = language.split_whitespace().next().unwrap_or("");
    let language = syntax.to_ascii_lowercase();
    let special = match &lines[first].kind {
        Kind::MathStart | Kind::MathSingle => "math",
        Kind::Html | Kind::HtmlStart => "html",
        _ if e.prefs.on("codeMath") && matches!(language.as_str(), "math" | "latex-math") => "math",
        _ if e.prefs.on("diagrams") => match language.as_str() {
            "mermaid" | "zenuml" => "mermaid",
            "sequence" | "sequence-diagram" => "sequence",
            "flow" | "flowchart" => "flow",
            _ => "",
        },
        _ => "",
    };
    let inside = group.contains(&active);
    let mut y = area.y;
    let action = Some(format!("goto:{}", lines[first].start));
    if special == "html"
        && let Some(clip) = crate::player::Clip::parse(&src, lines[first].start)
    {
        let video = clip.tag == "video";
        let (width, height) = if video {
            image_size(&src, (640., 360.), area.w)
        } else {
            (area.w.min(520.), 42.)
        };
        let width = width.max(area.w.min(200.));
        let rect = Rect::new(
            area.x + (area.w - width) * 0.5,
            y,
            width,
            if video {
                height.clamp(96., area.w.max(160.)) + 36.
            } else {
                height
            },
        );
        out.add(
            rect,
            Panel(if video { 0x17181b } else { t.block }, t.rule, 7.),
        );
        if video && let Some(path) = clip.poster.as_ref() {
            let base = crate::storage::image_root(lines.iter().map(|l| l.raw.as_str()), e.path);
            if let Resource::Ready {
                image,
                width: iw,
                height: ih,
            } = e.media.request(
                "image",
                path,
                e.path,
                base.as_deref(),
                width,
                t,
                e.prefs.on("online"),
            ) {
                let factor = (width / iw).min((rect.h - 36.) / ih);
                out.add(
                    Rect::new(
                        rect.x + (width - iw * factor) * 0.5,
                        y + (rect.h - 36. - ih * factor) * 0.5,
                        iw * factor,
                        ih * factor,
                    ),
                    Bitmap(image),
                )
            }
        }
        out.clips.push((clip, rect));
        y = rect.bottom() + 8.;
        if !inside {
            for i in group {
                out.positions[i] = area.y
            }
            return y;
        }
    } else if !special.is_empty() {
        let data = if lines[first].kind == Kind::MathSingle {
            src.trim().trim_matches('$').trim()
        } else {
            &src
        };
        let graph = if special == "math" {
            out.math.block(first, data)
        } else {
            diagram_source(&language, data)
        };
        let resource = e
            .media
            .request(special, &graph, e.path, None, area.w, t, false);
        let rendered = matches!(resource, Resource::Ready { .. });
        match resource {
            Resource::Ready {
                image,
                width,
                height,
            } => {
                let w = width.min(area.w);
                let h = (height * w / width.max(1.)).max(1.);
                let align = match special {
                    "html" => Align::Left,
                    "math" => Align::Center,
                    _ => t.diagram_align,
                };
                let x = area.x
                    + match align {
                        Align::Left => 0.,
                        Align::Center => (area.w - w) / 2.,
                        Align::Right => area.w - w,
                    };
                out.artwork(Rect::new(x, y, w, h), Bitmap(image), action);
                y += h + 8.;
            }
            Resource::Error(error) => {
                out.add(
                    Rect::new(area.x + 4., y, area.w, 23.),
                    Text(error, 0xc14e43, 12., false),
                );
                y += 25.
            }
            Resource::Waiting => (),
        }
        if !inside && rendered {
            for i in group {
                out.positions[i] = area.y
            }
            return y;
        }
    }
    let box_top = y;
    let box_index = out.art.len();
    let github = t.name == "GitHub" && t.custom_css.is_empty() && fenced;
    let font = normal.size * if github { 0.875 } else { t.mono_size };
    let lh = (font * if github { 1.57 } else { 1.52 }).round();
    let numbers = fenced && e.prefs.on("codeNumbers");
    let gutter = if numbers {
        let digits = (end - begin).to_string().len() as f32;
        if github {
            (26. + 10. * digits) * font / 14.
        } else {
            32. + digits * font * 0.5
        }
    } else {
        10.
    };
    // Courier's short ascenders put the optical center above the row center.
    let baseline = if github { font / 7. } else { 0. };
    y += 8. + baseline;
    let mut i = 0;
    let spans = if meta && !inside {
        Default::default()
    } else {
        e.media.highlight(&src, &language)
    };
    for n in group.clone() {
        out.positions[n] = y;
        let l = &lines[n];
        let marker = n < begin || n >= end;
        if marker && n != active {
            if meta && begin == end && n == last && !inside {
                out.artwork(
                    Rect::new(area.x, y, area.w, lh),
                    Fill(t.block),
                    Some(format!("goto:{}", lines[first].end())),
                );
                y += lh;
            }
            continue;
        }
        let mut projected = if !marker {
            let p = spans
                .get(i)
                .filter(|p| p.text == l.raw)
                .cloned()
                .unwrap_or_else(|| Projection::raw(&l.raw, 0..l.raw.len(), 0));
            i += 1;
            p
        } else {
            Projection::raw(&l.raw, 0..l.raw.len(), SYNTAX)
        };
        if projected.text.contains('\t') {
            projected.expand_tabs(e.prefs.indent_size(fenced));
        }
        if numbers && !marker {
            let inset = if github { 17. * font / 14. } else { 17. };
            out.artwork(
                Rect::new(area.x, y, gutter - inset, lh),
                Gutter(
                    (n - begin + 1).to_string(),
                    if github { 0x999999 } else { t.muted },
                    font * if github { 6. / 7. } else { 0.9 },
                ),
                Some("code-gutter".into()),
            );
        }
        let style = Style {
            face: if fenced { t.fence_face() } else { &t.code },
            size: font,
            line: lh,
            color: if meta && !inside {
                t.muted
            } else if github {
                0x111111
            } else {
                t.fg
            },
            bold: false,
            faded: normal.faded,
        };
        let w = if e.prefs.on("codeWrap") {
            area.w - gutter - 10.
        } else {
            1_000_000.
        };
        y = out.text(
            e,
            projected,
            n,
            Rect::new(area.x + gutter, y, w, lh),
            style,
            Align::Left,
        );
    }
    y = (y + 8. - baseline).max(box_top + lh + 16.);
    let block = Rect::new(area.x, box_top, area.w, y - box_top);
    out.art.insert(
        box_index,
        Art {
            rect: block,
            pic: if meta && !inside {
                Fill(mix(t.bg, t.block, 0.72))
            } else {
                Panel(
                    t.block,
                    if t.name == "GitHub" && t.custom_css.is_empty() {
                        0xe7eaed
                    } else {
                        t.rule
                    },
                    4.,
                )
            },
            action: None,
        },
    );
    if numbers {
        out.add(
            if github {
                Rect::new(
                    area.x + gutter - 9. * font / 14.,
                    box_top + 9.,
                    1.,
                    block.h - 16.,
                )
            } else {
                Rect::new(area.x + gutter - 10., box_top + 4., 1., block.h - 8.)
            },
            Fill(if github { 0xdddddd } else { t.rule }),
        )
    }
    if inside && fenced {
        let w = (language.len() as f32 * 7. + 45.)
            .clamp(181., area.w.max(181.))
            .min(area.w);
        let tag = Rect::new(area.right() - w, y + 3., w, 25.);
        out.add(tag.slide(0., 1.), Panel(t.block, mix(t.fg, t.bg, 0.78), 3.));
        out.add(tag, Panel(t.block, mix(t.rule, t.block, 0.6), 3.));
        let label = if language.is_empty() {
            e.prefs.tr("Language", "语言").to_string()
        } else {
            language
        };
        out.artwork(
            tag,
            Text(label, t.muted, 12., true),
            Some("language".into()),
        );
        y += 28.;
    }
    y + if t.name == "GitHub" && t.custom_css.is_empty() {
        6.
    } else {
        3.
    }
}
impl Typesetter<'_> {
    pub fn build(&mut self, width: f32) -> Page {
        self.reflow(width, Page::default())
    }
    pub fn reflow(&mut self, width: f32, previous: Page) -> Page {
        self.reflow_page(width, previous, false)
    }
    pub(crate) fn build_markdown(&mut self, width: f32) -> Page {
        self.reflow_page(width, Page::default(), true)
    }
    fn reflow_page(&mut self, width: f32, previous: Page, comparison: bool) -> Page {
        use Picture::*;
        let mut previous = if previous.matches_layout(self, width) {
            if previous.movement_only(self) {
                let mut page = previous;
                page.upstream = self.doc.upstream.then_some(self.doc.cursor());
                page.flow.cursor = self.doc.cursor();
                return page;
            }
            Previous::take(previous)
        } else {
            None
        };
        self.media
            .begin_pass(self.theme, self.prefs.on("physics"), self.mode.zoom);
        let t = self.theme;
        let d = self.doc;
        let zoom = self.mode.zoom.max(0.5);
        let pt = t.size * zoom;
        let src = self.mode.source;
        let github = !src && t.name == "GitHub" && t.custom_css.is_empty();
        let lh = if github {
            (pt * t.leading).floor()
        } else {
            (pt * t.leading).round()
        };
        let active = if d.readonly {
            usize::MAX
        } else {
            d.line(d.cursor())
        };
        let paragraph = d.index.paragraph(d.line(d.cursor()));
        let flow = Flow {
            generation: d.index.generation,
            active,
            cursor: d.cursor(),
            collapsed: d.sel.empty(),
            missing_cell: d.missing_cell,
            media_revision: self.media.revision,
            path: self.path.map(Path::to_owned),
            paragraph: paragraph.clone(),
            offsets: vec![(0, 0, 0.); d.lines() + 1],
            list_markers: vec![lists::Marker::default(); d.lines()],
            style: Some((t.clone(), self.prefs.clone(), self.mode)),
        };
        let math = if src {
            math::Equations::default()
        } else {
            math::Equations::collect(
                &d.index,
                self.prefs.get("mathNumber"),
                self.prefs.on("mathLines"),
            )
        };
        let mut out = Page {
            positions: vec![0.; d.lines()],
            upstream: d.upstream.then_some(d.cursor()),
            width,
            flow,
            math,
            ..Default::default()
        };
        out.rows
            .reserve(previous.as_ref().map_or(d.lines(), |p| p.rows.len()));
        if let Some(p) = &previous {
            out.art.reserve(p.art.len())
        }
        let source_size = pt * 0.91;
        let number_size = source_size * 0.86;
        let indent = if src && comparison {
            self.markdown_indent(number_size)
        } else if src {
            57.
        } else {
            ((width - (t.width - 2. * t.side_padding) * zoom) / 2.)
                .max(if width >= 576. {
                    t.side_padding
                } else {
                    t.side_padding.min(20.)
                })
                .min(width * 0.38)
        };
        let right = if src { 18. } else { indent };
        let max = (width - indent - right).max(64.);
        out.first_x = indent;
        let mut y: f32 = if src {
            14.
        } else if github && matches!(d.index.lines[0].kind, Kind::Heading(1)) {
            // The taller H1 line box already contributes to the top inset.
            t.top_padding - pt * 0.25
        } else if github && matches!(d.index.lines[0].kind, Kind::FenceStart(_)) {
            t.top_padding - 3.
        } else if width > 720. {
            t.top_padding
        } else if matches!(d.index.lines[0].kind, Kind::Empty | Kind::Plain) {
            t.top_padding.min(39.5)
        } else {
            t.top_padding.min(32.)
        };
        let mut n = 0;
        let features = self.prefs.features();
        let mut lists = lists::Sequences::new(d.index.strict);
        let mut list_indents = Vec::<f32>::new();
        let mut numbers = t.counters.headings();
        let mut syntax = (0, Vec::new());
        let lines = &d.index.lines;
        let focus = self.mode.focus;
        let dim = |n: usize| focus && !paragraph.contains(&n);
        let absolute = (!d.readonly && d.sel.empty()).then_some(d.cursor());
        let base =
            crate::storage::image_root(lines.iter().map(|line| line.raw.as_str()), self.path);
        while n < lines.len() {
            let l = &lines[n];
            let mut marker = lists.advance(l);
            let item = l.list().filter(|p| p.marker.is_some());
            if marker.continued {
                marker.outer = list_indents.get(marker.level).copied().unwrap_or_default();
            } else if let Some(item) = &item {
                list_indents.truncate(marker.level);
                marker.outer = list_indents.last().copied().unwrap_or(0.);
                let spacing = t.lists[usize::from(item.number.is_some())];
                list_indents.push(marker.outer + spacing.indent[marker.level.min(2)]);
            }
            out.flow.list_markers[n] = marker;
            y = (y * 64.).round() / 64.;
            out.positions[n] = y;
            out.flow.offsets[n] = (out.rows.len(), out.art.len(), y);
            let numbered = !src && numbers.is_some() && matches!(l.kind, Kind::Heading(_));
            if !numbered
                && let Some(end) = previous
                    .as_mut()
                    .and_then(|prev| prev.line(&mut out, self, n, y))
            {
                if !src
                    && item.is_some()
                    && let Some(row) = out.rows.get(out.flow.offsets[n].0)
                {
                    let depth = l.raw[..l.prefix].matches(['>', '〉', '》', '＞']).count();
                    let q = t.quote_style;
                    let block = (depth as f32 * (q.left + q.pad + q.border) * zoom)
                        .min((max - 64.).max(0.));
                    list_indents[marker.level] = (row.rect.x - indent - block) / pt;
                }
                n += 1;
                y = end;
                continue;
            }
            let caret = (n == active && d.sel.empty()).then(|| d.cursor().saturating_sub(l.start));
            let normal = Style {
                face: &t.body,
                size: pt,
                line: lh,
                color: t.fg,
                bold: false,
                faded: dim(n),
            };
            let area = Rect::new(indent, y, max, lh);
            if src {
                let size = source_size;
                let line = (size * 1.55).round();
                out.add(
                    Rect::new(5., y, indent - 18., line),
                    Text(
                        (n + 1).to_string(),
                        if n == active { t.fg } else { t.muted },
                        number_size,
                        false,
                    ),
                );
                if n == active {
                    out.add(
                        Rect::new(indent - 6., y, width - indent, line),
                        Fill(t.block),
                    )
                }
                let color = match l.kind {
                    Kind::Heading(_) => t.accent,
                    Kind::FenceStart(_)
                    | Kind::FenceEnd
                    | Kind::MathEnd
                    | Kind::MathStart
                    | Kind::Delimiter => t.muted,
                    _ => t.fg,
                };
                let mut p = source_line(&d.index, n, &mut syntax, self.media);
                if p.text.contains('\t') {
                    p.expand_tabs(self.prefs.indent_size(l.kind.code()));
                }
                y = out.text(
                    self,
                    p,
                    n,
                    area,
                    Style {
                        face: &t.code,
                        size,
                        line,
                        color,
                        bold: matches!(l.kind, Kind::Heading(_)),
                        faded: dim(n),
                    },
                    Align::Left,
                );
                n += 1;
                continue;
            }
            if l.kind.table() {
                let group = d.index.group(n);
                n = group.end;
                // Reserve the control strip even when it is hidden. Placing
                // the caret in a table must not cover text above or move cells.
                let mut table_area = area;
                if let Some(prev) = out
                    .rows
                    .iter()
                    .rev()
                    .find(|r| !r.projection.text.is_empty())
                {
                    table_area.y = table_area.y.max(prev.rect.bottom() + 29.);
                }
                y = table_block(self, &mut out, group, table_area, normal, comparison);
                continue;
            }
            if l.kind.fenced() || matches!(l.kind, Kind::Html | Kind::MathSingle) {
                let group = d.index.group(n);
                n = group.end;
                y = code_block(self, &mut out, group, area, normal, active);
                continue;
            }
            let mut style = normal;
            let mut x = indent;
            let mut padding = 0.;
            let mut prefix = l.prefix;
            let mut forced = None;
            let mut strike_task = false;
            let mut italic = false;
            let mut letter_case = LetterCase::Original;
            let mut align = if l.kind == Kind::Plain {
                t.align
            } else {
                Align::Left
            };
            let mut right_inset = 0.;
            let quote_depth = l.raw[..l.prefix]
                .matches(['>', '〉', '》', '＞'])
                .count()
                .max(marker.lazy_quote);
            match &l.kind {
                Kind::Plain if marker.lazy_quote > 0 => {
                    let q = t.quote_style;
                    let step = (q.left + q.pad + q.border) * zoom;
                    x += (quote_depth as f32 * step).min((area.w - 64.).max(0.));
                    right_inset = (q.right * zoom).min((area.right() - x - 64.).max(0.));
                    italic = q.italic;
                    style.color = t.quote;
                    align = Align::Left;
                }
                Kind::Empty if n != active && is_block_separator(lines, n) => {
                    // Adjacent block margins collapse into pure spacing rather than
                    // an editable stubby-caret line; explicit blank paragraphs stay full height.
                    let gap = if lines[n - 1].kind == Kind::Item && lines[n + 1].kind == Kind::Item
                    {
                        let list = |i: usize| {
                            &t.lists
                                [usize::from(lines[i].list().is_some_and(|p| p.number.is_some()))]
                        };
                        pt * list(n - 1).after.max(list(n + 1).before)
                    } else if github {
                        let before_head = matches!(lines[n + 1].kind, Kind::Heading(_));
                        let after_head =
                            matches!(lines[n - 1].kind, Kind::Heading(_) | Kind::Setext);
                        pt * match (before_head, after_head) {
                            (false, _) if matches!(lines[n + 1].kind, Kind::FenceStart(_)) => {
                                0.96875
                            }
                            (false, true) if lines[n + 1].kind == Kind::Item => 1.56,
                            (true, true) => 0.9375,
                            (true, false) => 1.11,
                            (false, true) if lines[n - 1].kind == Kind::Heading(3) => 0.84375,
                            _ => 0.8125,
                        }
                    } else {
                        pt * 0.78
                    };
                    y += gap;
                    n += 1;
                    continue;
                }
                Kind::Heading(level) => {
                    let sz = pt * t.heading[*level as usize - 1];
                    style = Style {
                        size: sz,
                        line: (sz * 1.32).round(),
                        bold: true,
                        face: &t.title,
                        color: if *level == 6 { t.muted } else { t.head_color },
                        ..style
                    };
                    if let Some(header) = t.headers.get(*level as usize - 1) {
                        style.face = &header.face;
                        style.color = header.color;
                        style.bold = header.bold;
                        align = header.align;
                        letter_case = header.case;
                        italic = header.italic;
                        style.line = (sz * header.line).round();
                        if n > 0 {
                            y += header.before * zoom
                        }
                        padding = header.after * zoom;
                    } else if github {
                        if *level <= 2 {
                            style.line = (sz * 1.22).round()
                        }
                        if n > 0 && lines[n - 1].kind != Kind::Empty {
                            y += pt
                                * if matches!(lines[n - 1].kind, Kind::Heading(_) | Kind::Setext) {
                                    0.9375
                                } else {
                                    1.1
                                }
                        }
                        padding = pt * 0.1875;
                    } else {
                        if n > 0 {
                            y += pt * 0.66
                        }
                        padding = pt * 0.45;
                    }
                    if n == active && self.prefs.on("sourceOnFocus") {
                        prefix = 0;
                    } else if n == active {
                        let marker = format!("H{level}");
                        let space = x.clamp(17., 33.);
                        out.artwork(
                            Rect::new(x - space + 1., y, space - 3., style.line),
                            Text(marker, t.muted, if x < 26. { 9. } else { 12. }, true),
                            Some("paragraph-menu".into()),
                        );
                        if d.cursor() > l.start && d.cursor() < l.start + prefix {
                            prefix = 0
                        }
                    }
                }
                Kind::Setext
                    if n != active
                        && !(self.prefs.on("sourceOnFocus") && n > 0 && n - 1 == active) =>
                {
                    n += 1;
                    continue;
                }
                Kind::Rule if n != active => {
                    out.add(Rect::new(x, y + lh / 2. - 1., max, 2.), Fill(t.rule));
                    out.rows.push(Row {
                        rect: Rect::new(x, y, max, lh),
                        line: out
                            .blank
                            .get_or_insert_with(|| Arc::new(ShapedLine::default()))
                            .clone(),
                        projection: Projection {
                            range: 0..l.raw.len(),
                            ..Default::default()
                        },
                        base: l.start,
                        logical: n,
                        cell: None,
                        stops: Default::default(),
                        optical_offset: 0.,
                        pieces: None,
                    });
                    y += lh;
                    n += 1;
                    continue;
                }
                Kind::Item => {
                    if n > 0 && lines[n - 1].kind == Kind::Item {
                        let nested = marker.level > out.flow.list_markers[n - 1].level;
                        let spacing =
                            &t.lists[usize::from(l.list().is_some_and(|p| p.number.is_some()))];
                        y += pt
                            * if nested {
                                spacing.nested
                            } else {
                                spacing.sibling
                            };
                    }
                    if n == active
                        && (self.prefs.on("sourceOnFocus") || d.cursor() < l.start + l.prefix)
                    {
                        prefix = 0;
                    }
                }
                Kind::Quote | Kind::Alert(_) => {
                    let level = l.raw[..l.prefix].matches(['>', '〉', '》', '＞']).count();
                    let q = t.quote_style;
                    if n > 0 && l.kind == Kind::Quote && lines[n - 1].kind != Kind::Quote {
                        y += q.before * zoom;
                    }
                    let step = (q.left + q.pad + q.border) * zoom;
                    x += (level as f32 * step).min((area.w - 64.).max(0.));
                    right_inset = (q.right * zoom).min((area.right() - x - 64.).max(0.));
                    italic = l.kind == Kind::Quote && q.italic;
                    style.color = t.quote;
                    if let Kind::Alert(name) = &l.kind {
                        let (color, icon, title) = alert_style(name);
                        if alert_title(l.content()).is_some() {
                            out.add(Rect::new(x, y, pt, lh), Symbol(icon, color));
                            x += pt + 7.;
                            style.color = color;
                            style.bold = true;
                            if n != active {
                                forced = Some(Projection::raw(title, l.prefix..l.raw.len(), 0))
                            }
                        } else {
                            style.color = t.fg
                        }
                    }
                    if n == active
                        && (self.prefs.on("sourceOnFocus") || d.cursor() < l.start + l.prefix)
                    {
                        prefix = 0
                    }
                }
                Kind::Toc if n != active => {
                    let mut entries = std::array::from_fn::<_, 6, _>(|_| None);
                    let toc = t.counters.outline(&d.index, true, features);
                    let [head, foot] = t.toc_spacing.unwrap_or([t.size / 2.; 2]);
                    let filled = !toc.is_empty();
                    if filled {
                        y += head * zoom
                    }
                    for (pos, level, label) in toc {
                        let link =
                            entries[level as usize - 1].get_or_insert_with(|| t.toc_entry(level));
                        let left = (link.left * zoom).min((max - 56.).max(0.));
                        let width = (max - left - link.right * zoom).max(56.);
                        let link_style = Style {
                            face: &link.face,
                            size: link.size * zoom,
                            line: link.line * zoom,
                            color: link.color,
                            bold: link.bold,
                            faded: normal.faded,
                        };
                        let flags = if link.italic { ITALIC } else { 0 }
                            | if link.underline { UNDER } else { 0 };
                        let mut text = Projection::raw(&label, 0..label.len(), flags);
                        text.transform_case(link.case);
                        let whole = shape(self.window, &text, link_style, t);
                        let parts = wrap(&text, &whole, width, 0.);
                        y += link.before * zoom;
                        let mut display = |line: ShapedLine| {
                            let w = f32::from(line.width()).max(2.);
                            out.artwork(
                                Rect::new(indent + left, y, w, link_style.line),
                                Inline(Box::new(line)),
                                Some(format!("goto:{pos}")),
                            );
                            y += link_style.line;
                        };
                        if parts.len() == 1 {
                            display(whole);
                        } else {
                            for part in parts {
                                display(shape(self.window, &text.part(part), link_style, t))
                            }
                        }
                        y += link.after * zoom;
                    }
                    if filled {
                        y += foot * zoom
                    }
                    if y > area.y
                        || d.index
                            .lines
                            .iter()
                            .any(|l| matches!(l.kind, Kind::Heading(_)))
                    {
                        n += 1;
                        continue;
                    }
                }
                Kind::Image(path) => {
                    let r = self.media.request(
                        "image",
                        path,
                        self.path,
                        base.as_deref(),
                        max,
                        t,
                        self.prefs.on("online"),
                    );
                    let action = Some(format!("goto:{}", l.start));
                    match r {
                        Resource::Ready {
                            image,
                            width,
                            height,
                        } => {
                            let (w, h) = image_size(&l.raw, (width, height), max);
                            out.artwork(
                                Rect::new(x + (max - w) * 0.5, y, w, h),
                                Bitmap(image),
                                action,
                            );
                            y += h + 6.;
                            if n != active {
                                n += 1;
                                continue;
                            }
                        }
                        Resource::Waiting => style.color = t.muted,
                        Resource::Error(error) => {
                            out.artwork(Rect::new(x, y, pt, lh), Symbol("photo", t.muted), action);
                            if n != active {
                                forced = Some(Projection::raw(
                                    &format!("{path}  ·  {error}"),
                                    0..l.raw.len(),
                                    SYNTAX,
                                ))
                            }
                            x += pt + 7.;
                        }
                    }
                }
                Kind::Reference => {
                    style.color = t.muted;
                    style.size *= 0.9
                }
                _ => (),
            }
            if marker.continued {
                x += (pt * marker.outer).min((area.right() - x - 64.).max(0.));
                align = Align::Left;
                if n != active || d.cursor() >= l.start + marker.strip {
                    prefix = marker.strip.max(l.prefix);
                }
                if marker.checked {
                    style.color = t.task_color.unwrap_or(t.muted);
                    strike_task = t.task_strike;
                }
            }
            if let Some(p) = item {
                let spaces = marker.indent;
                let depth = if spaces != 0 {
                    marker.level.max(1)
                } else {
                    marker.level
                }
                .min(2);
                let label = if p.number.is_some() {
                    lists::label(&t.ordered[depth], marker.number)
                } else {
                    lists::label(&t.bullets[depth], marker.number)
                };
                let bullet = p.number.is_none() && matches!(label.as_str(), "•" | "◦" | "▪");
                let ink = if label == "▪" || t.name == "Newsprint" {
                    t.fg
                } else {
                    mix(t.bg, t.fg, 0.68)
                };
                let shaped = (!label.is_empty() && p.task.is_none() && !bullet).then(|| {
                    shape(
                        self.window,
                        &Projection::raw(&label, 0..label.len(), 0),
                        Style {
                            color: ink,
                            ..normal
                        },
                        t,
                    )
                });
                let spacing = &t.lists[usize::from(p.number.is_some())];
                let step = pt * spacing.indent[depth];
                let gap = if t.custom_css.is_empty() { 0.5 } else { 0.2 };
                let gutter = shaped
                    .as_ref()
                    .map_or(step, |line| step.max(f32::from(line.width()) + pt * gap));
                // In a nested list the ancestors own the indentation, even
                // across a change of marker type. Literal spaces are for a
                // detached indented item without a parent.
                let left = x;
                x += gutter
                    + pt * if marker.level == 0 {
                        spaces as f32 * 0.52
                    } else {
                        marker.outer
                    };
                // A multi-digit label may be wider than the CSS minimum.
                list_indents[marker.level] = (x - left) / pt;
                if let Some(id) = p.task {
                    let checked = l.raw.as_bytes()[id] != b' ';
                    let edge = pt * if t.name == "Gothic" { 0.95 } else { 1.0 };
                    let rise = pt * if t.name == "Gothic" { 0.29 } else { 0.04 };
                    out.artwork(
                        Rect::new(x - gutter, y + (lh - edge) / 2. - rise, edge, edge),
                        Check(checked, mix(t.bg, t.fg, 0.24)),
                        Some(format!("check:{}", l.start + id)),
                    );
                    if checked {
                        style.color = t.task_color.unwrap_or(t.muted);
                        strike_task = t.task_strike
                    }
                } else if !label.is_empty() {
                    if bullet {
                        let square = label == "▪";
                        let dim = pt * if square { 0.43 } else { 0.47 };
                        out.add(
                            Rect::new(x - gutter, y + (lh - dim) * 0.5, dim, dim),
                            Bullet {
                                color: ink,
                                ring: label == "◦",
                                square,
                            },
                        );
                    } else if let Some(line) = shaped {
                        out.add(Rect::new(x - gutter, y, gutter, lh), Inline(Box::new(line)));
                    }
                }
            }
            let mut last = n + 1;
            if l.kind == Kind::Plain
                && !marker.continued
                && marker.lazy_quote == 0
                && !self.prefs.on("preserve")
            {
                while last < lines.len() && lines[last].kind == Kind::Plain {
                    last += 1
                }
            }
            let mut p = forced.unwrap_or_else(|| {
                if last > n + 1 {
                    joined(&lines[n..last], absolute, features)
                } else {
                    project_at(l, absolute, prefix..l.raw.len(), features)
                }
            });
            if prefix == 0 && l.prefix > 0 && n == active {
                let mut fixed = project(l, caret, l.prefix..l.raw.len(), features);
                fixed.text.insert_str(0, &l.raw[..l.prefix]);
                fixed.range.start = 0;
                for span in &mut fixed.spans {
                    span.show.start += l.prefix;
                    span.show.end += l.prefix
                }
                fixed.spans.insert(
                    0,
                    Span {
                        show: 0..l.prefix,
                        src: 0..l.prefix,
                        flags: SYNTAX,
                    },
                );
                p = fixed;
            }
            if strike_task || italic {
                for s in &mut p.spans {
                    if strike_task {
                        s.flags |= STRIKE;
                    }
                    if italic {
                        s.flags |= ITALIC;
                    }
                }
            }
            if let Kind::Heading(level) = l.kind
                && let Some(seq) = &mut numbers
            {
                let label = seq.next(level);
                if prefix == l.prefix {
                    p.prepend_label(&label)
                }
            }
            p.transform_case(letter_case);
            let start_y = y;
            let row_start = out.rows.len();
            let w = (area.right() - x - right_inset).max(64.);
            y = out.rich_text(self, p, n, Rect::new(x, y, w, style.line), style, align);
            if quote_depth > 0 {
                for j in 0..quote_depth {
                    let stroke = match &l.kind {
                        Kind::Alert(name) if j == 0 => alert_style(name).0,
                        _ => t.quote_style.color,
                    };
                    let q = t.quote_style;
                    let left = indent + (q.left + j as f32 * (q.left + q.pad + q.border)) * zoom;
                    if left >= x {
                        break;
                    }
                    out.add(
                        Rect::new(left, start_y, q.border * zoom, y - start_y),
                        Fill(stroke),
                    );
                }
            }
            if let Kind::Heading(level) = l.kind {
                if let Some(header) = t.headers.get(level as usize - 1) {
                    y += header.pad * zoom;
                    if header.rule > 0. {
                        let length = header.rule_width.map_or(w, |width| (width * zoom).min(w));
                        out.add(
                            Rect::new(x + (w - length) / 2., y, length, header.rule * zoom),
                            Fill(header.rule_color),
                        );
                        y += header.rule * zoom
                    }
                } else if level as usize <= t.head_rule {
                    if github {
                        out.add(Rect::new(x, y, w, 1.), Fill(0xeeeeee));
                    } else {
                        y += pt * 0.4;
                        out.add(Rect::new(x, y, w, 1.), Fill(t.rule))
                    }
                }
            }
            if last > n + 1 {
                for row in &mut out.rows[row_start..] {
                    row.logical = last - 1
                }
                out.positions[n + 1..last].fill(area.y);
                out.flow.offsets[n + 1..last].fill((out.rows.len(), out.art.len(), y));
            }
            y += padding;
            n = last;
        }
        out.flow.offsets[n] = (out.rows.len(), out.art.len(), y);
        self.media.end_pass();
        out.height = y + if src { 45. } else { 125. };
        out
    }
}

pub struct PaintOptions<'a> {
    pub offset: (f32, f32),
    pub area: Rect,
    pub is_focused: bool,
    pub blink: bool,
    pub matches: &'a [Range<usize>],
    pub spelling: &'a [(Range<usize>, bool)],
    pub field: bool,
}
impl Page {
    pub fn paint(&self, brush: &mut Brush, d: &Document, t: &Theme, opts: PaintOptions) {
        self.paint_with_selection(brush, d, t, opts, d.sel.range());
    }

    pub(crate) fn paint_with_selection(
        &self,
        brush: &mut Brush,
        d: &Document,
        t: &Theme,
        opts: PaintOptions,
        sel: Range<usize>,
    ) {
        let (ox, oy) = opts.offset;
        let clip = opts.area;
        brush.clip(clip, |b| {
            for art in &self.art {
                let r = art.rect.slide(ox, oy);
                if !clip.intersects(r) {
                    continue;
                }
                match &art.pic {
                    Picture::Panel(bg, edge, radius) => b.stroke(r, *radius, *bg, *edge, 1.),
                    Picture::Fill(c) => b.fill(r, *c),
                    Picture::Gutter(label, c, pt) => {
                        b.label_face(r, label, *pt, *c, font("Menlo"), 2)
                    }
                    Picture::Text(label, c, pt, center) => {
                        b.label_with(r, label, *pt, *c, false, u8::from(*center))
                    }
                    Picture::Inline(line) => b.draw(line, r.x, r.y, r.h),
                    Picture::Bitmap(im) => b.image(r, im.clone()),
                    Picture::Symbol(symbol, c) => b.icon(r, symbol, r.w, *c),
                    Picture::Bullet {
                        color,
                        ring,
                        square,
                    } => {
                        if *square {
                            b.fill(r, *color);
                        } else if *ring {
                            b.stroke(r, r.w * 0.5, t.bg, *color, (r.w * 0.14).max(1.));
                        } else {
                            b.round(r, r.w * 0.5, *color);
                        }
                    }
                    Picture::Check(checked, c) => {
                        b.stroke(
                            r,
                            if t.name == "Pixyll" { r.w / 2. } else { 3. },
                            if *checked { t.check_color() } else { t.bg },
                            if *checked { t.check_color() } else { *c },
                            1.2,
                        );
                        if *checked {
                            b.icon(r, "checkmark", r.w - 3., 0xffffff)
                        }
                    }
                }
            }
            let mut miss = 0;
            let mut found = opts
                .matches
                .partition_point(|r| r.end < self.rows.first().map_or(0, |r| r.range().start));
            let i = self
                .positions
                .partition_point(|&y| y < clip.y - oy)
                .saturating_sub(2);
            let first = self.rows.partition_point(|row| row.logical < i);
            for row in self.rows.iter().skip(first) {
                let r = row.rect.slide(ox, oy);
                if r.y > clip.bottom()
                    && self
                        .positions
                        .get(row.logical)
                        .is_some_and(|pos| *pos + oy > clip.bottom())
                {
                    break;
                }
                if !r.intersects(clip) {
                    continue;
                }
                let rr = row.range();
                let underline = |range: &Range<usize>| {
                    let x1 = ox + row.x_at(range.start);
                    let x2 = ox + row.x_at(range.end);
                    Rect::new(x1.min(x2), r.y, (x2 - x1).abs(), r.h)
                };
                if let Some(pieces) = &row.pieces {
                    for piece in pieces.iter() {
                        piece.background(b, r, t, f32::from(row.line.font_size))
                    }
                } else {
                    for span in &row.projection.spans {
                        if span.flags & (MARK | INLINE_CODE) == 0 {
                            continue;
                        }
                        let mut tile =
                            underline(&(span.src.start + row.base..span.src.end + row.base));
                        tile.y += tile.h * 0.10;
                        tile.h *= 0.80;
                        if span.flags & MARK != 0 {
                            b.round(tile, 2., t.mark)
                        } else if t.name == "Gothic" && t.custom_css.is_empty() {
                            b.stroke(tile.inset(-1.), 1., t.inline, 0xcccccc, 1.);
                        } else {
                            b.round(tile, 3., t.inline)
                        }
                    }
                }
                while found < opts.matches.len() && opts.matches[found].end <= rr.start {
                    found += 1
                }
                for hit in opts.matches[found..]
                    .iter()
                    .take_while(|v| v.start < rr.end)
                {
                    let mut r = underline(hit);
                    let pad = (r.h - f32::from(row.line.font_size) * 1.36).max(0.) / 2.;
                    r.y += pad;
                    r.h -= 2. * pad;
                    b.fill(r, if t.dark { 0x87632e } else { 0xffecd5 })
                }
                if !sel.is_empty() && sel.start <= rr.end && sel.end > rr.start {
                    let mut region = underline(&sel);
                    if sel.end > rr.end {
                        region.w += 4.
                    }
                    b.fill(
                        region,
                        if opts.is_focused {
                            t.select
                        } else {
                            mix(t.fg, t.bg, 0.82)
                        },
                    );
                }
                if let Some(pieces) = &row.pieces {
                    for piece in pieces.iter() {
                        piece.draw(
                            b,
                            r,
                            r.y.round() + row.optical_offset,
                            t,
                            f32::from(row.line.font_size),
                        )
                    }
                } else if !row.line.text.is_empty() {
                    b.draw(&row.line, r.x, r.y.round() + row.optical_offset, r.h);
                }
                while miss < opts.spelling.len() && opts.spelling[miss].0.end <= rr.start {
                    miss += 1;
                }
                for (range, grammar) in opts.spelling[miss..]
                    .iter()
                    .take_while(|(r, _)| r.start < rr.end)
                {
                    if !d.readonly
                        && sel.is_empty()
                        && (range.start..=range.end).contains(&d.cursor())
                    {
                        continue;
                    }
                    let u = underline(range);
                    let color = if *grammar { 0x3486d8 } else { 0xe45352 };
                    for i in 0..(u.w / 4.).ceil() as usize {
                        b.round(
                            Rect::new(u.x + i as f32 * 4., u.bottom() - 3., 2., 1.6),
                            0.8,
                            color,
                        );
                    }
                }
                if let Some(mark) = &d.marked
                    && mark.start < rr.end
                    && mark.end > rr.start
                {
                    let r = underline(mark);
                    b.fill(Rect::new(r.x, r.bottom() - 2., r.w, 1.4), t.focus)
                }
            }
            if opts.is_focused && opts.blink && sel.is_empty() && !d.readonly {
                let mut r = self.caret(d.cursor()).slide(ox, oy);
                r.x = r.x.round();
                r.y += r.h * 0.09;
                r.h *= 0.82;
                r.w = if opts.field { 1.5 } else { 1.8 };
                if clip.intersects(r) {
                    b.round(r, 0.7, t.focus)
                }
            }
        })
    }
}
