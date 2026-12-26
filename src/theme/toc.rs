//! Measure the six link styles independently. The table of contents is a
//! projection of headings and can be styled separately from the sidebar.
use super::{Theme, font_value};
use crate::{markdown::LetterCase, settings::Prefs};
use serde_json::Value;
use std::sync::Arc;

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Entry {
    pub left: f32,
    pub right: f32,
    pub before: f32,
    pub after: f32,
    pub size: f32,
    pub line: f32,
    pub color: u32,
    pub face: String,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub case: LetterCase,
}

impl Theme {
    pub(crate) fn toc_css(&self, s: &mut String) {
        // Keep the theme's own display and indentation declarations overridable.
        s.push_str(":where(.md-toc,.md-toc-content,.md-toc-item){display:block}:where(.md-toc-content){padding:.5rem 0 .5rem .45rem}:where(.md-toc-item){font-size:.875rem;line-height:1.5714286;overflow-wrap:anywhere}:where(.md-toc-inner){text-decoration:none}");
        for i in 1..6 {
            s.push_str(&format!(
                ":where(.md-toc-h{}){{margin-left:{}rem}}",
                i + 1,
                i as f32 * 1.35
            ));
        }
    }
    pub(crate) fn toc_entry(&self, level: u8) -> Entry {
        let i = usize::from(level - 1);
        if let Some(styles) = &self.toc_styles {
            return styles[i].clone();
        }
        Entry {
            left: self.size * (0.45 + 1.35 * i as f32),
            right: 0.,
            before: 0.,
            after: 0.,
            size: self.size * 0.875,
            line: self.size * 1.375,
            color: self.accent,
            face: self.body.clone(),
            bold: false,
            italic: false,
            underline: false,
            case: LetterCase::default(),
        }
    }
}

impl Entry {
    pub(super) fn measure(data: &Value, theme: &Theme, p: &Prefs) -> Arc<[Self; 6]> {
        let value = |el: &str, name: &str, default: f32| {
            data[el][name]
                .as_f64()
                .map(|v| v as f32)
                .filter(|v| v.is_finite())
                .unwrap_or(default)
        };
        Arc::new(std::array::from_fn(|i| {
            let item = format!(".md-toc-h{}", i + 1);
            let link = format!("{item} .md-toc-inner");
            let css = &data[&link];
            let mut style = theme.toc_entry((i + 1) as u8);
            if !css.is_object() {
                return style;
            }
            let spacing = |el: &str, side: &str| {
                value(el, &format!("margin-{side}"), 0.) + value(el, &format!("padding-{side}"), 0.)
            };
            let inset = |side: &str| {
                [".md-toc", ".md-toc-content", &item, &link]
                    .into_iter()
                    .map(|el| spacing(el, side))
                    .sum::<f32>()
                    .clamp(0., 600.)
            };
            style.left = inset("left");
            style.right = inset("right");
            style.before = spacing(&item, "top").clamp(0., 240.);
            style.after = spacing(&item, "bottom").clamp(0., 240.);
            let measured = value(&link, "font-size", style.size).clamp(6., 140.);
            let line = value(&item, "line-height", measured * 1.53).max(value(
                &link,
                "line-height",
                measured,
            ));
            if p.number("fontSize") == 0 {
                style.size = measured;
            }
            style.line = style.size * (line / measured).clamp(1., 5.);
            style.color = css["color"].as_u64().map_or(theme.accent, |c| c as u32);
            if p.get("font").is_empty()
                && let Some(face) = css["font-family"]
                    .as_str()
                    .map(font_value)
                    .filter(|s| !s.is_empty())
            {
                style.face = theme.local.alias(face);
            }
            style.bold = css["font-weight"]
                .as_str()
                .and_then(|v| v.parse::<u16>().ok())
                .is_some_and(|n| n >= 550);
            style.italic = css["font-style"] == "italic";
            style.underline = css["text-decoration-line"]
                .as_str()
                .is_some_and(|s| s.contains("underline"));
            style.case = match css["text-transform"].as_str() {
                Some("uppercase") => LetterCase::Upper,
                Some("lowercase") => LetterCase::Lower,
                _ => LetterCase::default(),
            };
            style
        }))
    }
}
