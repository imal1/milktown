use super::*;
use std::fmt::Write;

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Quote {
    pub before: f32,
    pub left: f32,
    pub right: f32,
    pub pad: f32,
    pub border: f32,
    pub color: u32,
    pub italic: bool,
}

/// List dimensions are in ems, matching both WebKit's computed styles and
/// the document zoom. The outer block margins collapse at a blank line.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ListLayout {
    pub indent: [f32; 3],
    pub before: f32,
    pub after: f32,
    pub nested: f32,
    pub sibling: f32,
}

impl ListLayout {
    pub(super) fn builtin(name: &str, ordered: bool) -> Self {
        let (ul, ol, gap, space) = match name {
            "GitHub" => (1.5, 1.625, 0.4375, 1.34),
            "Night" => (1.5, 1.625, 0.4, 1.30),
            "Gothic" => (1.41, 1.53, 0.41, 1.19),
            "Newsprint" => (1.5, 1.56, 0.425, 1.23),
            "Pixyll" => (1.5, 1.775, 0.42, 1.25),
            "Whitey" => (1.5, 1.5, 0.44, 1.25),
            _ => (1.5, 1.5, 0.4, 1.25),
        };
        Self {
            indent: [if ordered { ol } else { ul }; 3],
            before: space,
            after: space,
            nested: if name == "Whitey" { 0.18 } else { 0.22 },
            sibling: gap,
        }
    }
    pub(super) fn measure(&mut self, data: &Value, size: f32, selectors: [&str; 4]) {
        let dimension = |selector: &str, prop: &str, fallback: f32| {
            data[selector][prop]
                .as_f64()
                .map(|n| (n as f32 / size).clamp(0., 12.))
                .unwrap_or(fallback)
        };
        for (depth, indent) in self.indent.iter_mut().enumerate() {
            let selector = selectors[depth];
            *indent = dimension(selector, "padding-left", *indent)
                + dimension(selector, "margin-left", 0.);
        }
        self.before = dimension(selectors[0], "margin-top", self.before);
        self.after = dimension(selectors[0], "margin-bottom", self.after);
        self.nested = dimension(selectors[1], "margin-top", self.nested);
        self.sibling = dimension(selectors[3], "margin-top", self.sibling).max(dimension(
            selectors[3],
            "margin-bottom",
            0.,
        ));
    }
}

pub(super) fn align(data: &Value) -> Align {
    match data["text-align"].as_str() {
        Some("center" | "-webkit-center") => Align::Center,
        Some("right" | "end" | "-webkit-right") => Align::Right,
        _ => Align::Left,
    }
}
pub(super) fn is_italic(data: &Value) -> bool {
    matches!(data["font-style"].as_str(), Some("italic" | "oblique"))
}

impl Theme {
    pub fn check_color(&self) -> u32 {
        match self.name.as_str() {
            "Night" if self.custom_css.is_empty() => 0x62bee3,
            "Pixyll" | "Whitey" if self.custom_css.is_empty() => self.fg,
            _ => self.accent,
        }
    }
    pub(super) fn typography(&mut self) {
        let pt = self.size;
        self.quote_style = Quote {
            before: 0.,
            left: 0.,
            right: 0.,
            pad: (pt * 1.25 - 4.).max(4.),
            border: 4.,
            color: self.rule,
            italic: false,
        };
        let mut q = self.quote_style;
        self.task_strike = matches!(
            self.name.as_str(),
            "GitHub" | "Newsprint" | "Gothic" | "Whitey" | "Night" | "Pixyll"
        );
        match self.name.as_str() {
            "GitHub" => {
                self.quote_style.before = pt * 0.5;
                return;
            }
            "Gothic" => {
                q.before = pt * 0.4;
                q.border = 1.;
                q.color = 0x808080;
                self.quote = 0x707070;
                self.inline = self.bg;
                self.top_padding = 56.;
            }
            "Night" => {
                q.before = pt * 0.625;
                q.left = pt * 1.875;
                q.pad = pt;
                q.right = pt;
                q.border = 2.;
                self.quote = 0xb8bfc6;
            }
            "Newsprint" => {
                q.before = pt * 0.7;
                q.border = 4.;
                q.left = pt * 2.;
                q.right = pt * 0.5;
                q.pad = pt * 1.1875;
                q.italic = true;
                q.color = 0xb8b8b8;
                self.quote = 0x656565;
            }
            "Pixyll" => {
                q.before = pt * 0.4;
                q.pad = pt;
                q.color = 0x777777;
                q.italic = true;
                q.border = 5.;
                self.quote = 0x505050;
            }
            "Whitey" => {
                self.justify = true;
                q.before = pt * 0.4;
                self.bullets = std::array::from_fn(|_| "square".into());
                q.border = 1.;
                q.pad = pt;
                q.left = pt;
                self.quote = self.fg;
            }
            _ => return,
        }
        self.quote_style = q;
        for n in 0..6 {
            let mut h = Heading {
                align: Align::Left,
                case: LetterCase::Original,
                italic: false,
                color: self.head_color,
                face: self.title.clone(),
                bold: true,
                line: 1.3,
                rule: 0.,
                rule_color: self.rule,
                rule_width: None,
                before: pt * 0.65,
                after: pt * 0.65,
                pad: 0.,
            };
            match self.name.as_str() {
                "Gothic" => {
                    h.bold = false;
                    h.align = if n < 2 { Align::Center } else { Align::Left };
                    if n < 2 {
                        h.case = LetterCase::Upper;
                        h.line = 1.55;
                        h.before = pt * 2.4;
                        h.after = pt * if n == 0 { 1.25 } else { 1.5 };
                    }
                }
                "Whitey" => {
                    h.bold = false;
                    h.align = Align::Center;
                    h.italic = n >= 2;
                    h.before = pt * 2.2;
                    h.after = pt * 1.2;
                    if n == 1 {
                        h.rule = 1.;
                        h.rule_color = self.fg;
                        h.after = pt * 0.72;
                        h.rule_width = Some(100.);
                        h.pad = pt * 0.7;
                    }
                }
                "Newsprint" => {
                    h.bold = n == 1 || n >= 3;
                    h.before = pt * 2.15;
                    h.after = pt * 0.4;
                    if n == 0 {
                        h.rule = 1.;
                        h.pad = pt * 0.7;
                        h.rule_color = 0xc3c1ba;
                        h.after = pt * 0.53;
                    }
                }
                "Night" => {
                    h.bold = n == 1 || n == 5;
                    h.line = 1.25;
                    h.before = pt * 0.75;
                    h.after = pt * if n == 0 { 0.78 } else { 0.96 };
                }
                "Pixyll" => {
                    h.line = 1.18;
                    h.before = pt * 1.1;
                    h.after = pt * if n == 0 { 0.56 } else { 0.4 };
                }
                _ => (),
            }
            self.headers.push(h);
        }
    }

    pub(super) fn typography_css(&self, s: &mut String) {
        let q = self.quote_style;
        let _ = write!(
            s,
            "blockquote{{margin-top:{}px;margin-left:{}px;margin-right:{}px;border-left:{}px solid #{:06x};padding-left:{}px;color:#{:06x};font-style:{}}}",
            q.before + self.size * 0.78,
            q.left,
            q.right,
            q.border,
            q.color,
            q.pad,
            self.quote,
            if q.italic { "italic" } else { "normal" },
        );
        for (tag, style) in ["ul", "ol"].into_iter().zip(self.lists) {
            let _ = write!(
                s,
                "{tag}{{padding-left:{}em;margin-top:{}em;margin-bottom:{}em}}li {tag}{{margin-top:{}em;margin-bottom:0}}{tag}>li+li{{margin-top:{}em}}",
                style.indent[0], style.before, style.after, style.nested, style.sibling
            );
        }
        for (i, level) in self.headers.iter().enumerate() {
            let n = i + 1;
            let align = match level.align {
                Align::Left => "left",
                Align::Right => "right",
                Align::Center => "center",
            };
            let case = match level.case {
                LetterCase::Upper => "uppercase",
                LetterCase::Lower => "lowercase",
                LetterCase::Original => "none",
            };
            let _ = write!(
                s,
                "h{n}{{text-transform:{case};text-align:{align};font-weight:{};font-style:{};line-height:{};margin-top:{}px;margin-bottom:{}px;padding-bottom:{}px}}",
                if level.bold {
                    if self.name == "Pixyll" { 900 } else { 700 }
                } else {
                    400
                },
                if level.italic { "italic" } else { "normal" },
                level.line,
                level.before + self.size * 0.78,
                level.after + self.size * 0.78,
                level.pad
            );
            if let Some(width) = level.rule_width {
                let _ = write!(
                    s,
                    "h{n}::after{{content:'';display:block;margin:{}px auto 0;width:{width}px;height:{}px;background:#{:06x}}}h{n}{{padding-bottom:0}}",
                    level.pad, level.rule, level.rule_color
                );
            } else if level.rule > 0. {
                let _ = write!(
                    s,
                    "h{n}{{border-bottom:{}px solid #{:06x}}}",
                    level.rule, level.rule_color
                );
            }
        }
        if self.justify {
            s.push_str("p{text-align:justify}ul{list-style-type:square}");
        }
        if self.task_strike {
            s.push_str(".task-list-done{text-decoration:line-through;opacity:.75}");
        }
    }
}
