use crate::mac;
use gpui::{
    App, Bounds, BoxShadow, ContentMask, Font, FontWeight, Pixels, RenderImage, ShapedLine,
    TextAlign, TextRun, Window, fill, font, point, px, quad, rgb, rgba, size,
};
use std::{cell::RefCell, collections::HashMap, sync::Arc};
pub const SYSTEM: &str = ".SystemUIFont";
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}
impl Rect {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self {
            x,
            y,
            w: w.max(0.),
            h: h.max(0.),
        }
    }
    pub fn right(self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(self) -> f32 {
        self.y + self.h
    }
    pub fn inset(self, d: f32) -> Self {
        Self::new(self.x + d, self.y + d, self.w - 2. * d, self.h - 2. * d)
    }
    pub fn slide(self, dx: f32, dy: f32) -> Self {
        Self::new(self.x + dx, self.y + dy, self.w, self.h)
    }
    pub fn contains(self, x: f32, y: f32) -> bool {
        x >= self.x && x <= self.right() && y >= self.y && y <= self.bottom()
    }
    pub fn intersects(self, r: Self) -> bool {
        self.right() >= r.x && self.bottom() >= r.y && self.x <= r.right() && self.y <= r.bottom()
    }
    pub fn gp(self) -> Bounds<Pixels> {
        Bounds::new(point(px(self.x), px(self.y)), size(px(self.w), px(self.h)))
    }
}
impl From<Bounds<Pixels>> for Rect {
    fn from(b: Bounds<Pixels>) -> Self {
        Self::new(
            b.left().into(),
            b.top().into(),
            b.size.width.into(),
            b.size.height.into(),
        )
    }
}
pub struct Brush<'a> {
    pub w: &'a mut Window,
    pub cx: &'a mut App,
}
type Icons = HashMap<(String, u32, u32), Arc<RenderImage>>;
thread_local! {static ICONS:RefCell<Icons>=RefCell::new(HashMap::new());}
impl Brush<'_> {
    pub fn clip(&mut self, r: Rect, f: impl FnOnce(&mut Brush)) {
        self.w
            .with_content_mask(Some(ContentMask { bounds: r.gp() }), |w| {
                f(&mut Brush { w, cx: self.cx })
            });
    }
    pub fn fill(&mut self, r: Rect, c: u32) {
        if r.w > 0. && r.h > 0. {
            self.w.paint_quad(fill(r.gp(), rgb(c)))
        }
    }
    pub fn alpha(&mut self, r: Rect, c: u32, a: u8) {
        if r.w > 0. && r.h > 0. {
            self.w.paint_quad(fill(r.gp(), rgba((c << 8) | a as u32)))
        }
    }
    pub fn round(&mut self, r: Rect, radius: f32, c: u32) {
        if r.w > 0. && r.h > 0. {
            self.w
                .paint_quad(quad(r.gp(), radius, rgb(c), 0., rgb(c), Default::default()))
        }
    }
    pub fn stroke(&mut self, r: Rect, radius: f32, c: u32, border: u32, width: f32) {
        if r.w > 0. && r.h > 0. {
            self.w.paint_quad(quad(
                r.gp(),
                radius,
                rgb(c),
                width,
                rgb(border),
                Default::default(),
            ))
        }
    }
    pub fn shadow(&mut self, r: Rect, radius: f32, strength: u8) {
        self.w.paint_drop_shadows(
            r.gp(),
            radius.into(),
            &[
                BoxShadow {
                    color: rgba(strength as u32).into(),
                    offset: point(px(0.), px(4.)),
                    blur_radius: px(18.),
                    spread_radius: px(0.),
                    inset: false,
                },
                BoxShadow {
                    color: rgba((strength / 2) as u32).into(),
                    offset: point(px(0.), px(1.)),
                    blur_radius: px(3.),
                    spread_radius: px(0.),
                    inset: false,
                },
            ],
        )
    }
    pub fn image(&mut self, r: Rect, img: Arc<RenderImage>) {
        if r.w > 0. && r.h > 0. {
            let _ = self
                .w
                .paint_image(r.gp(), r.gp(), 0f32.into(), img, 0, false);
        }
    }
    pub fn icon(&mut self, r: Rect, symbol: &str, pt: f32, c: u32) {
        let key = (symbol.to_string(), c, pt.ceil() as u32);
        let icon = ICONS.with_borrow_mut(|cache| {
            if let Some(im) = cache.get(&key) {
                return Some(im.clone());
            }
            let im = mac::bitmap(0, symbol, c, key.2)?;
            if cache.len() > 512 {
                cache.clear()
            }
            cache.insert(key, im.clone());
            Some(im)
        });
        if let Some(im) = icon {
            self.image(
                Rect::new(
                    (r.x + (r.w - pt) / 2.).round(),
                    (r.y + (r.h - pt) / 2.).round(),
                    pt,
                    pt,
                ),
                im,
            )
        }
    }
    pub fn line(&self, s: &str, face: Font, pt: f32, c: u32) -> ShapedLine {
        let s = s.replace(['\n', '\r'], " ");
        let run = TextRun {
            len: s.len(),
            font: face,
            color: rgb(c).into(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        self.w
            .text_system()
            .shape_line(s.into(), px(pt), &[run], None)
    }
    pub fn draw(&mut self, line: &ShapedLine, x: f32, y: f32, h: f32) {
        let _ = line.paint(
            point(px(x), px(y)),
            px(h),
            TextAlign::Left,
            None,
            self.w,
            self.cx,
        );
    }
    pub fn label(&mut self, r: Rect, s: &str, pt: f32, c: u32) {
        self.label_with(r, s, pt, c, false, 0)
    }
    pub fn center(&mut self, r: Rect, s: &str, pt: f32, c: u32) {
        self.label_with(r, s, pt, c, false, 1)
    }
    pub fn bold(&mut self, r: Rect, s: &str, pt: f32, c: u32) {
        self.label_with(r, s, pt, c, true, 0)
    }
    pub fn label_with(&mut self, r: Rect, s: &str, pt: f32, c: u32, bold: bool, align: u8) {
        let mut face = font(SYSTEM);
        if bold {
            face.weight = FontWeight::SEMIBOLD
        }
        self.label_face(r, s, pt, c, face, align)
    }
    pub fn label_face(&mut self, r: Rect, s: &str, pt: f32, c: u32, face: Font, align: u8) {
        if r.w < 4. || r.h <= 0. || s.is_empty() {
            return;
        }
        let mut line = self.line(s, face.clone(), pt, c);
        if f32::from(line.width()) > r.w {
            let n = line.closest_index_for_x(px((r.w - pt * 1.15).max(0.)));
            let clipped = line.text.get(..n).unwrap_or("").trim_end();
            line = self.line(&format!("{clipped}…"), face, pt, c);
        }
        let rem = (r.w - f32::from(line.width())).max(0.);
        let x = r.x
            + match align {
                1 => rem / 2.,
                2 => rem,
                _ => 0.,
            };
        self.draw(&line, x.round(), r.y.round(), r.h);
    }
}

// Small writing tools share the same optical size across macOS releases.
// Sizes below are in points, relative to the button's center.
impl Brush<'_> {
    pub fn tool_glyph(&mut self, id: &str, x: f32, y: f32, c: u32) {
        let pt = |u: f32, v: f32| point(px(x + u), px(y + v));
        let mut path = match id {
            "arrow" | "image-local" => gpui::PathBuilder::fill(),
            "code" => gpui::PathBuilder::stroke(px(1.35)),
            _ => gpui::PathBuilder::stroke(px(1.05)),
        };
        match id {
            "side-clear" => {
                path.move_to(pt(-2.3, -5.2));
                path.line_to(pt(-7.5, 0.));
                path.line_to(pt(-2.3, 5.2));
                path.move_to(pt(-7.3, 0.));
                path.line_to(pt(8., 0.));
            }
            "bold" => {
                path.move_to(pt(-3.8, -4.6));
                path.line_to(pt(0.6, -4.6));
                path.cubic_bezier_to(pt(0.5, -0.35), pt(4., -4.6), pt(4., -0.35));
                path.line_to(pt(-2.2, -0.35));
                path.line_to(pt(0.7, -0.35));
                path.cubic_bezier_to(pt(0.8, 4.35), pt(4.55, -0.35), pt(4.55, 4.35));
                path.line_to(pt(-3.8, 4.35));
                path.move_to(pt(-2.2, 4.35));
                path.line_to(pt(-2.2, -4.6));
            }
            "italic" => {
                path.move_to(pt(-1.6, -4.75));
                path.line_to(pt(3., -4.75));
                path.move_to(pt(0.8, -4.75));
                path.line_to(pt(-1.4, 4.35));
                path.move_to(pt(-3.6, 4.35));
                path.line_to(pt(0.9, 4.35));
            }
            "code" => {
                for d in [-1., 1.] {
                    path.move_to(pt(d * 3.1, -3.));
                    path.line_to(pt(d * 5.6, -0.4));
                    path.line_to(pt(d * 3.1, 2.25));
                }
                path.move_to(pt(1.3, -5.9));
                path.line_to(pt(-1.45, 5.1));
            }
            "link" => {
                for d in [-1., 1.] {
                    path.move_to(pt(-d * 1.4, -d * 2.6));
                    path.line_to(pt(d * 0.9, -d * 4.45));
                    path.cubic_bezier_to(
                        pt(d * 4.8, -d * 0.9),
                        pt(d * 3.7, -d * 6.8),
                        pt(d * 7.9, -d * 3.5),
                    );
                    path.line_to(pt(d * 2.5, d * 1.4));
                }
                path.move_to(pt(-2.4, 2.4));
                path.line_to(pt(2.4, -2.4));
            }
            "image-local" => {
                self.round(Rect::new(x - 4.75, y - 3.5, 2.65, 2.65), 1.4, c);
                path.move_to(pt(-6.5, 3.));
                path.line_to(pt(-3., 0.7));
                path.line_to(pt(-0.9, 2.1));
                path.line_to(pt(2.1, -2.));
                path.line_to(pt(6.5, 2.));
                path.line_to(pt(6.5, 6.5));
                path.line_to(pt(-6.5, 6.5));
                path.close();
                for dx in [-6.5, 5.5] {
                    self.fill(Rect::new(x + dx, y - 5.5, 1., 12.), c)
                }
                self.fill(Rect::new(x - 6.5, y - 5.5, 13., 1.), c);
            }
            "quote" => {
                for dx in [-6.5, 1.3] {
                    self.round(Rect::new(x + dx, y - 5.4, 5.2, 5.25), 1.5, c);
                    path.move_to(pt(dx + 4.65, -2.));
                    path.line_to(pt(dx + 4.65, 0.65));
                    path.curve_to(pt(dx + 0.5, 4.48), pt(dx + 4.65, 4.48));
                }
            }
            "list-menu" => {
                for dy in [-4.45, 0., 4.45] {
                    self.round(Rect::new(x - 11.25, y + dy - 1., 2., 2.), 1., c);
                    self.round(Rect::new(x - 7.25, y + dy - 0.5, 9., 1.), 0.5, c)
                }
                return;
            }
            "arrow" => {
                path.move_to(pt(-3.1, -1.65));
                path.line_to(pt(3.1, -1.65));
                path.line_to(pt(0., 1.9));
                path.close();
            }
            "more-menu" => {
                for dx in [-3.2, 0., 3.] {
                    self.round(Rect::new(x + dx - 1.15, y - 1.25, 2.125, 2.125), 1.05, c);
                }
                return;
            }
            _ => {
                self.icon(
                    Rect::new(x - 8., y - 8., 16., 16.),
                    "textformat.size",
                    13.,
                    c,
                );
                return;
            }
        }
        if let Ok(shape) = path.build() {
            self.w.paint_path(shape, rgb(c))
        }
    }
}

// File tree pictograms share a 16-point grid with disclosure controls.
impl Brush<'_> {
    pub fn file_glyph(&mut self, x: f32, y: f32, c: u32, folder: bool) {
        if folder {
            self.round(Rect::new(x, y - 6., 6., 5.), 1.4, c);
            self.round(Rect::new(x, y - 4., 13., 9.), 1.35, c);
            self.fill(Rect::new(x, y - 4., 5., 2.), c);
            return;
        }
        let point_at = |a: f32, b: f32| point(px(x + a), px(y + b));
        let mut path = gpui::PathBuilder::stroke(px(1.));
        path.move_to(point_at(0.5, 6.5));
        for (a, b) in [
            (0.5, -6.5),
            (7.5, -6.5),
            (11.5, -2.5),
            (11.5, 6.5),
            (0., 6.5),
        ] {
            path.line_to(point_at(a, b));
        }
        path.move_to(point_at(7.5, -6.5));
        path.line_to(point_at(7.5, -2.5));
        path.line_to(point_at(11.5, -2.5));
        for j in [-0.5, 1.5, 3.5] {
            path.move_to(point_at(3., j));
            path.line_to(point_at(9., j));
        }
        if let Ok(path) = path.build() {
            self.w.paint_path(path, rgb(c));
        }
    }
}

impl Brush<'_> {
    pub fn disclosure(&mut self, x: f32, y: f32, color: u32, expanded: bool) {
        let at = |a: f32, b: f32| {
            if expanded {
                point(px(x - b), px(y + a - 1.))
            } else {
                point(px(x + a), px(y + b))
            }
        };
        let mut path = gpui::PathBuilder::fill();
        path.move_to(at(-2., -4.));
        path.line_to(at(2.6, 0.));
        path.line_to(at(-2., 4.));
        path.close();
        if let Ok(p) = path.build() {
            self.w.paint_path(p, rgb(color))
        }
    }
}

// Keep highlights on original UTF-8 boundaries even for characters whose
// lowercase form expands (for example dotted capital I).
fn quick_marks(name: &str, query: &str) -> Vec<std::ops::Range<usize>> {
    if query.is_empty() {
        return vec![];
    }
    let lower = name.to_lowercase();
    let exact = lower.find(query).map(|start| start..start + query.len());
    let mut ranges: Vec<std::ops::Range<usize>> = Vec::new();
    let mut rest = query.chars().peekable();
    let mut offset = 0;
    for (i, c) in name.char_indices() {
        let mut bold = false;
        for folded in c.to_lowercase() {
            if let Some(exact) = &exact {
                bold |= exact.contains(&offset);
            } else if rest.peek() == Some(&folded) {
                bold = true;
                rest.next();
            }
            offset += folded.len_utf8();
        }
        if bold {
            if let Some(last) = ranges.last_mut()
                && last.end == i
            {
                last.end += c.len_utf8()
            } else {
                ranges.push(i..i + c.len_utf8())
            }
        }
    }
    if exact.is_none() && rest.next().is_some() {
        ranges.clear()
    }
    ranges
}

impl Brush<'_> {
    pub fn quick_label(&mut self, r: Rect, text: &str, query: &str, c: u32) {
        let mut runs = Vec::new();
        let mut end = 0;
        let mut push = |len, bold| {
            if len > 0 {
                let face = font("Open Sans");
                runs.push(TextRun {
                    len,
                    font: if bold { face.bold() } else { face },
                    color: rgb(c).into(),
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                });
            }
        };
        for range in quick_marks(text, query) {
            push(range.start - end, false);
            push(range.len(), true);
            end = range.end
        }
        push(text.len() - end, false);
        let line = self
            .w
            .text_system()
            .shape_line(text.to_owned().into(), px(14.), &runs, None);
        self.clip(r, |b| b.draw(&line, r.x, r.y, r.h));
    }
}
#[cfg(test)]
mod quick_tests {
    use super::*;
    #[test]
    fn highlight_unicode_and_subsequences() {
        let pieces = |s: &str, q: &str| {
            quick_marks(s, q)
                .into_iter()
                .map(|r| s[r].to_string())
                .collect::<Vec<_>>()
        };
        assert_eq!(pieces("İstanbul Notes", "stan"), ["stan"]);
        assert_eq!(pieces("İstanbul Notes", "i\u{307}"), ["İ"]);
        assert_eq!(pieces("雨季手记.md", "雨手"), ["雨", "手"]);
        assert_eq!(pieces("Rain 🌈.md", "rai"), ["Rai"]);
        assert!(pieces("notes", "notes/").is_empty());
    }
}
