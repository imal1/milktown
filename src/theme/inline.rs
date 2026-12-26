use super::Theme;
use serde_json::Value;

/// Horizontal insets are em units of the surrounding paragraph. The font
/// scale, radius and border belong to the inline box, separate from fences.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Inline {
    pub scale: f32,
    pub left: f32,
    pub right: f32,
    pub height: f32,
    pub shift: f32,
    pub radius: f32,
    pub border: f32,
    pub edge: u32,
    pub fg: Option<u32>,
}

impl Inline {
    fn new(scale: f32, inset: f32, height: f32, radius: f32) -> Self {
        Self {
            scale,
            left: inset,
            right: inset,
            height,
            radius,
            ..Default::default()
        }
    }
    pub(super) fn measure(&mut self, data: &Value, pt: f32, fg: u32) {
        let num = |key: &str, default: f32| data[key].as_f64().map_or(default, |n| n as f32);
        let color = |key: &str| data[key].as_u64().map(|n| n as u32);
        self.border = num("border-top-width", self.border).clamp(0., 8.);
        self.edge = color("border-top-color").unwrap_or(self.edge);
        self.radius = num("border-top-left-radius", self.radius).clamp(0., 40.);
        self.scale = (num("font-size", pt * self.scale) / pt).clamp(0.4, 2.5);
        self.fg = color("color").filter(|v| *v != fg);
        let side = |p: &str, b: &str| ((num(p, 0.) + num(b, 0.)) / pt).clamp(0., 4.);
        self.left = side("padding-left", "border-left-width");
        self.right = side("padding-right", "border-right-width");
        self.height = (self.scale * 1.15
            + side("padding-top", "border-top-width")
            + side("padding-bottom", "border-bottom-width"))
        .clamp(0.6, 4.);
    }
    fn css(&self, size: f32, background: u32) -> String {
        let scale = self.scale;
        let inset = |n: f32| (n * size - self.border).max(0.) / (size * scale);
        let v = inset((self.height - scale * 1.15) * 0.5);
        let color = self
            .fg
            .map_or_else(|| "inherit".into(), |c| format!("#{c:06x}"));
        format!(
            "font-size:{scale}em;padding:{v}em {}em {v}em {}em;background:#{background:06x};border:{}px solid #{:06x};border-radius:{}px;color:{color}",
            inset(self.right),
            inset(self.left),
            self.border,
            self.edge,
            self.radius
        )
    }
}
impl Theme {
    pub(super) fn inline_styles(&mut self) {
        self.link_underline = matches!(self.name.as_str(), "Night" | "Pixyll");
        self.mark = if self.name == "Night" {
            0x6c613a
        } else {
            0xfff3cc
        };
        self.highlight = Inline::new(1., 0.2, 1.45, 3.);
        self.inline_code = Inline::new(0.87, 0.44, 1.31, 3.);
        match self.name.as_str() {
            "Gothic" => {
                self.inline_code = Inline::new(0.8125, 0.41, 1.24, 0.);
                self.inline_code.shift = -0.5;
                self.highlight.scale = 16. / 17.;
                self.mark = 0xfdf1ca;
                self.inline_code.border = 1.;
                self.inline_code.edge = 0xcccccc;
            }
            "GitHub" => {
                self.inline_code.shift = 0.75;
                self.inline_code.border = 1.;
                self.inline_code.edge = 0xe9e9e9;
            }
            "Newsprint" => {
                self.inline_code.shift = 0.75;
                self.mark = 0xf4e9c0;
                self.inline = 0xdadada;
                self.inline_code.radius = 0.;
            }
            "Night" => {
                self.inline = 0x2c3135;
            }
            "Pixyll" => {
                self.inline = 0xfbfbfb;
                self.inline_code = Inline::new(0.87, 0.44, 1.28, 5.);
                self.inline_code.shift = 1.;
                self.inline_code.fg = Some(0x777777)
            }
            "Whitey" => {
                self.inline = self.bg;
                self.inline_code = Inline::new(0.89, 0.44, 1.29, 2.);
                self.inline_code.border = 1.;
                self.inline_code.edge = 0xf0f0f0;
                self.highlight.height = 1.25;
            }
            _ => {}
        }
    }
    pub(super) fn inline_css(&self, s: &mut String) {
        use std::fmt::Write;
        let _ = write!(
            s,
            "a{{text-decoration:{}}}code,kbd{{{}}}mark{{{}}}pre code{{font-size:inherit;padding:0;border:none;background:none;color:inherit}}",
            if self.link_underline {
                "underline"
            } else {
                "none"
            },
            self.inline_code.css(self.size, self.inline),
            self.highlight.css(self.size, self.mark)
        );
    }
}
