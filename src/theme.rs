mod counters;
mod inline;
mod local;
mod toc;
mod typography;
use crate::{markdown::LetterCase, table::Align};
use crate::{settings::Prefs, storage::root};
use serde_json::{Value, json};
use std::{collections::HashSet, fs, path::Path};

#[derive(Debug, Clone, PartialEq)]
pub struct Heading {
    pub align: Align,
    pub case: LetterCase,
    pub italic: bool,
    pub rule_width: Option<f32>,
    pub color: u32,
    pub face: String,
    pub bold: bool,
    pub line: f32,
    pub rule: f32,
    pub rule_color: u32,
    pub before: f32,
    pub after: f32,
    pub pad: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TableStyle {
    pub padding_x: f32,
    pub padding_y: f32,
    pub padding_shift: [f32; 2],
    pub header: u32,
    pub normal: u32,
    pub alternate: u32,
    pub rule: Option<u32>,
    pub rule_width: f32,
    // Top edge, header divider, body divider and bottom edge.
    pub horizontal: [Option<(f32, u32)>; 4],
    pub colors: [u32; 2],
    pub size: [f32; 2],
    pub line: [f32; 2],
    pub uppercase: [bool; 2],
    pub header_bold: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Theme {
    pub name: String,
    pub body: String,
    pub title: String,
    pub code: String,
    pub size: f32,
    pub leading: f32,
    pub width: f32,
    pub bg: u32,
    pub fg: u32,
    pub accent: u32,
    pub muted: u32,
    pub rule: u32,
    pub aside: u32,
    pub panel: u32,
    pub block: u32,
    pub inline: u32,
    pub mark: u32,
    pub inline_code: inline::Inline,
    pub highlight: inline::Inline,
    pub inline_face: String,
    pub link_underline: bool,
    pub select: u32,
    pub focus: u32,
    pub heading: [f32; 6],
    pub head_color: u32,
    pub head_rule: usize,
    pub mono_size: f32,
    pub dark: bool,
    pub custom_css: String,
    pub diagram_align: Align,
    pub(crate) diagram_css: String,
    pub headers: Vec<Heading>,
    pub side_padding: f32,
    pub top_padding: f32,
    pub quote: u32,
    pub quote_style: typography::Quote,
    pub align: Align,
    pub justify: bool,
    pub lists: [typography::ListLayout; 2],
    pub ordered: [String; 3],
    pub bullets: [String; 3],
    pub task_color: Option<u32>,
    pub task_strike: bool,
    pub(crate) counters: counters::Counters,
    pub(crate) toc_spacing: Option<[f32; 2]>,
    toc_styles: Option<std::sync::Arc<[toc::Entry; 6]>>,
    table_style: Option<TableStyle>,
    base_css: String,
    local: local::LocalFiles,
}
pub fn mix(a: u32, b: u32, t: f32) -> u32 {
    let channel = |shift: u32| {
        (((a >> shift & 255) as f32 * (1. - t) + (b >> shift & 255) as f32 * t).round() as u32)
            << shift
    };
    channel(16) | channel(8) | channel(0)
}
pub fn color(v: &str) -> Option<u32> {
    let s = v.trim().trim_end_matches("!important").trim();
    if let Some(h) = s.strip_prefix('#') {
        let hex = if h.len() == 3 {
            h.chars().flat_map(|c| [c, c]).collect::<String>()
        } else {
            h.get(..6)?.into()
        };
        return u32::from_str_radix(&hex, 16).ok();
    }
    if s.starts_with("rgb") {
        let mut p = s
            .split_once('(')?
            .1
            .split([',', ')', ' '])
            .filter_map(|n| n.trim().parse::<u8>().ok())
            .map(u32::from);
        return Some(p.next()? << 16 | p.next()? << 8 | p.next()?);
    }
    match s {
        "white" => Some(0xffffff),
        "black" => Some(0),
        "red" => Some(0xff0000),
        "gray" | "grey" => Some(0x808080),
        "blue" => Some(0x0000ff),
        _ => None,
    }
}
pub fn css_number(v: &str) -> Option<f32> {
    v.trim()
        .trim_end_matches("!important")
        .trim()
        .trim_end_matches(['p', 'x', 'r', 'e', 'm', 't'])
        .parse::<f32>()
        .ok()
        .filter(|v| v.is_finite())
}
fn font_value(v: &str) -> String {
    let f = v
        .split(',')
        .next()
        .unwrap_or("")
        .trim()
        .trim_matches(['\'', '"']);
    match f {
        "-apple-system" | "system-ui" | "sans-serif" => ".SystemUIFont".into(),
        "monospace" => "Menlo".into(),
        "serif" => "Georgia".into(),
        _ => f.to_owned(),
    }
}
impl Theme {
    pub fn fence_face(&self) -> &str {
        if self.name == "GitHub" && self.custom_css.is_empty() {
            "Courier"
        } else {
            &self.code
        }
    }

    pub fn from_prefs(p: &Prefs, dark: bool) -> Self {
        Self::new(p, p.theme(dark))
    }
    pub fn new(p: &Prefs, name: &str) -> Self {
        let mut t = Self {
            counters: Default::default(),
            toc_spacing: None,
            toc_styles: None,
            name: name.into(),
            body: "Helvetica Neue".into(),
            title: "Helvetica Neue".into(),
            code: "Menlo".into(),
            size: 16.,
            leading: 1.6,
            width: 860.,
            bg: 0xffffff,
            fg: 0x333333,
            accent: 0x4183c4,
            muted: 0,
            rule: 0xe7e7e7,
            aside: 0xfafafa,
            panel: 0xffffff,
            block: 0xf8f8f8,
            inline: 0xf3f3f3,
            mark: 0xfff3cc,
            inline_code: Default::default(),
            highlight: Default::default(),
            inline_face: String::new(),
            link_underline: false,
            select: 0xb6d6ff,
            focus: 0x087bff,
            heading: [2.25, 1.75, 1.5, 1.25, 1., 1.],
            head_color: 0x333333,
            head_rule: 2,
            mono_size: 0.9,
            dark: false,
            custom_css: String::new(),
            diagram_align: match p.get("diagramAlign") {
                "left" => Align::Left,
                "right" => Align::Right,
                _ => Align::Center,
            },
            diagram_css: String::new(),
            headers: vec![],
            side_padding: 30.,
            top_padding: 46.,
            quote: 0,
            quote_style: Default::default(),
            align: Align::Left,
            justify: false,
            lists: std::array::from_fn(|i| typography::ListLayout::builtin(name, i == 1)),
            ordered: std::array::from_fn(|_| "decimal".into()),
            bullets: ["disc".into(), "circle".into(), "square".into()],
            task_color: None,
            task_strike: false,
            table_style: None,
            base_css: String::new(),
            local: local::LocalFiles::default(),
        };
        match name {
            "GitHub" => {
                t.body = "Open Sans".into();
                t.title = "Open Sans".into();
            }
            "Night" => {
                t.bg = 0x363b40;
                t.title = "Lucida Grande".into();
                t.body = "Helvetica Neue".into();
                t.fg = 0xc5cbd1;
                t.head_color = 0xe3e3e3;
                t.accent = 0xe0e0e0;
                t.block = 0x2e3338;
                t.rule = 0x484e54;
                t.aside = 0x2c3033;
                t.heading = [2.32, 1.51, 1.15, 1.06, 1., 1.];
                t.head_rule = 0;
                t.select = 0x495d79;
            }
            "Newsprint" => {
                t.bg = 0xf3f2ee;
                t.fg = 0x1f0909;
                t.head_color = 0x1f0909;
                t.body = "PT Serif".into();
                t.title = "PT Serif".into();
                t.size = 16.;
                t.heading = [1.875, 1.3125, 1.2, 1., 1., 1.];
                t.accent = 0x065588;
                t.width = 700.;
                t.leading = 1.5;
                t.block = 0xe9e8e4;
                t.rule = 0xd4cec4;
                t.aside = 0xeceae4;
                t.head_rule = 0;
            }
            "Gothic" => {
                t.body = "TeX Gyre Adventor".into();
                t.title = "TeX Gyre Adventor".into();
                t.bg = 0xfcfcfc;
                t.fg = 0x111111;
                t.head_color = t.fg;
                t.accent = 0x990000;
                t.width = 860.;
                t.head_rule = 0;
                t.size = 17.;
                t.leading = 1.65;
                t.heading = [1.875, 1.41, 1.26, 1.18, 1.05, 1.];
            }
            "Pixyll" => {
                t.body = "Merriweather".into();
                t.title = "Lato".into();
                t.width = 860.;
                t.size = 20.;
                t.leading = 1.78;
                t.accent = 0x555577;
                t.head_rule = 0;
                t.heading = [2.6, 1.84, 1.3, 1.17, 1.05, 1.];
            }
            "Whitey" => {
                t.body = "Palatino".into();
                t.title = "Palatino".into();
                t.width = 860.;
                t.accent = 0x1694e0;
                t.size = 19.;
                t.leading = 1.52;
                t.head_rule = 0;
                t.heading = [3., 1.5, 1.32, 1.12, 1., 1.];
            }
            _ => (),
        }
        let dir = root().join("Themes");
        t.local.watch(&dir);
        let mut custom = String::new();
        let mut visited = HashSet::new();
        if !name.contains(['/', '\\']) && name.len() < 200 {
            for s in [
                format!("{name}.css"),
                "base.user.css".into(),
                format!("{}.user.css", name.to_ascii_lowercase()),
            ] {
                let file = dir.join(s);
                t.local.watch(&file);
                if let Some(css) = read_sheet(&dir, &file, &mut visited, &mut t.local) {
                    custom.push_str(&css);
                    custom.push('\n')
                }
            }
        }

        if !p.get("font").is_empty() {
            t.body = p.get("font").into()
        }
        if p.number("width") > 0 {
            t.width = (p.number("width") as f32).clamp(240., 3200.)
        }
        if p.number("fontSize") > 0 {
            t.size = (p.number("fontSize") as f32).clamp(9., 60.)
        }
        t.muted = mix(t.fg, t.bg, 0.43);
        t.quote = t.muted;
        t.typography();
        t.inline_styles();
        let selected = |key: &str, options: &[&str]| options.contains(&p.get(key));
        let option = |key: &str, values: &[&str]| {
            if selected(key, values) {
                p.get(key)
            } else {
                ""
            }
        };
        let theme = option(
            "mermaidTheme",
            &["base", "default", "dark", "forest", "neutral", "night"],
        );
        let curve = option("mermaidCurve", &["linear", "basis", "natural", "step"]);
        let seq = option("sequenceStyle", &["hand", "simple"]);
        let align = option("diagramAlign", &["left", "center", "right"]);
        t.diagram_css = format!(
            ":root{{--sequence-theme:{seq};--mermaid-theme:{theme};--mermaid-sequence-numbers:{};--mermaid-flowchart-curve:{curve};--mermaid--gantt-left-padding:{}}}.md-diagram-panel-preview{{text-align:{align}}}pre{{tab-size:{}}}",
            if p.on("mermaidNumbers") { "on" } else { "off" },
            p.number("ganttPad").min(1000),
            p.code_tab_stop()
        );

        if !custom.trim().is_empty() {
            t.base_css = t.css();
            t.headers.clear();
            t.apply_css(&custom);
            t.body = t.local.alias(t.body);
            t.code = t.local.alias(t.code);
            t.title = t.local.alias(t.title);
            t.custom_css = custom;
        }
        t.dark = (t.bg >> 16) * 299 + ((t.bg >> 8) & 255) * 587 + (t.bg & 255) * 114 < 128000;
        t.muted = mix(t.fg, t.bg, 0.43);
        t.panel = if t.dark {
            mix(t.bg, 0xffffff, 0.055)
        } else {
            0xffffff
        };
        if t.dark {
            t.focus = 0x4ca4ff;
        }
        t
    }
    pub fn apply_css(&mut self, css: &str) {
        let mut vars = std::collections::BTreeMap::new();
        for rule in css.split('}') {
            let Some((selectors, props)) = rule.rsplit_once('{') else {
                continue;
            };
            let selectors = selectors.rsplit("*/").next().unwrap_or("");
            for prop in props.split(';') {
                let Some((name, v)) = prop.trim().split_once(':') else {
                    continue;
                };
                let name = name.trim();
                let value = v.trim().trim_end_matches("!important").trim();
                if name.starts_with("--") {
                    vars.insert(name, value);
                }
                let v = if let Some(key) =
                    value.strip_prefix("var(").and_then(|s| s.strip_suffix(')'))
                {
                    vars.get(key.trim()).copied().unwrap_or(value)
                } else {
                    value
                };
                for selector in selectors.split(',') {
                    let key = selector.split_whitespace().last().unwrap_or("");
                    match (key, name) {
                        (".md-diagram-panel-preview", "text-align") => {
                            self.diagram_align = match v {
                                "left" | "start" => Align::Left,
                                "right" | "end" => Align::Right,
                                _ => Align::Center,
                            }
                        }
                        ("body" | "html" | ":root" | "#write", "font-family") => {
                            self.body = font_value(v)
                        }
                        ("code" | ".md-fences" | ".CodeMirror" | "pre", "font-family") => {
                            self.code = font_value(v)
                        }
                        (
                            "body" | "html" | ":root" | "#write",
                            "background" | "background-color" | "--bg-color",
                        ) => {
                            if let Some(c) = color(v) {
                                self.bg = c
                            }
                        }
                        ("body" | "html" | ":root" | "#write", "color" | "--text-color") => {
                            if let Some(c) = color(v) {
                                self.fg = c;
                                self.head_color = c
                            }
                        }
                        ("a", "color") | (_, "--primary-color") => {
                            if let Some(c) = color(v) {
                                self.accent = c
                            }
                        }
                        ("#write", "width" | "max-width") => {
                            if let Some(n) = css_number(v) {
                                self.width = n.clamp(240., 3200.)
                            }
                        }
                        ("html" | "body" | "#write", "font-size") => {
                            if let Some(n) = css_number(v) {
                                self.size = n.clamp(9., 60.)
                            }
                        }
                        ("html" | "body" | "#write" | "p", "line-height") => {
                            if let Some(n) = css_number(v) {
                                self.leading = if n > 6. { n / self.size } else { n }.clamp(1., 3.)
                            }
                        }
                        (
                            "pre" | ".md-fences" | ".CodeMirror",
                            "background-color" | "background",
                        ) => {
                            if let Some(c) = color(v) {
                                self.block = c
                            }
                        }
                        ("code", "background-color" | "background") => {
                            if let Some(c) = color(v) {
                                self.inline = c
                            }
                        }
                        ("#typora-sidebar", "background-color" | "background")
                        | (_, "--side-bar-bg-color") => {
                            if let Some(c) = color(v) {
                                self.aside = c
                            }
                        }
                        ("h1" | "h2" | "h3" | "h4" | "h5" | "h6", attr) => {
                            let id = key.as_bytes()[1] as usize - 49;
                            match attr {
                                "color" => {
                                    if let Some(c) = color(v) {
                                        self.head_color = c
                                    }
                                }
                                "font-family" => self.title = font_value(v),
                                "font-size" => {
                                    if let Some(n) = css_number(v) {
                                        self.heading[id] =
                                            if v.ends_with("px") { n / self.size } else { n }
                                                .clamp(0.6, 6.)
                                    }
                                }
                                _ => (),
                            }
                        }
                        _ => (),
                    }
                }
            }
        }
    }
    pub fn table(&self) -> TableStyle {
        if let Some(table) = self.table_style {
            return table;
        }
        let line = (self.leading * self.size).floor();
        let border = if self.name == "Night" {
            0x474d55
        } else {
            0xdddddd
        };
        let mut table = TableStyle {
            padding_x: 12.,
            padding_y: 6.,
            padding_shift: [0.; 2],
            header: self.bg,
            normal: self.bg,
            alternate: self.block,
            rule: Some(border),
            rule_width: 1.,
            horizontal: [Some((1., border)); 4],
            colors: [self.fg; 2],
            size: [self.size; 2],
            line: [line; 2],
            uppercase: [false; 2],
            header_bold: true,
        };
        match self.name.as_str() {
            "Newsprint" => {
                table.padding_x = 5.;
                table.padding_y = 4.;
                table.padding_shift[0] = 1.;
                table.header = 0xdadada;
                table.alternate = 0xe8e7e7;
                table.rule = None;
                table.horizontal = [None; 4];
                table.size = [16.; 2];
                table.line = [24.; 2];
                table.uppercase[0] = true;
            }
            "Gothic" => {
                table.padding_x = 8.;
                table.padding_y = 7.;
                table.padding_shift[1] = 3.5;
                table.size = [self.size * (16. / 17.); 2];
                table.line = [table.size[0] * (23. / 16.); 2];
                table.colors = [0x323232; 2];
                table.alternate = self.bg;
                table.rule = None;
                table.horizontal = [None, Some((1., 0xdddddd)), Some((1., 0xdddddd)), None];
            }
            "Pixyll" => {
                table.padding_y = 8.;
                table.size = [self.size * 0.825; 2];
                table.line = [self.size * 1.45, self.size * 1.4];
                table.colors = [0x323232; 2];
                table.alternate = self.bg;
                table.rule = None;
                table.horizontal = [None, Some((2., 0x323232)), Some((1., 0x323232)), None];
            }
            "Night" => {
                table.alternate = self.bg;
                table.padding_x = 11.;
                table.colors[0] = self.head_color;
            }
            _ => (),
        }
        table
    }
    pub fn css(&self) -> String {
        if !self.base_css.is_empty() {
            return format!("{}\n{}", self.base_css, self.custom_css);
        }
        let mut s = format!(
            "html {{font-size:{size}px}} body {{margin:0;color:var(--text-color,#{:06x});background:var(--bg-color,#{:06x});font-family:'{}',sans-serif;line-height:{}}} #write {{max-width:{}px;padding:46px 30px;margin:auto;overflow-wrap:break-word;box-sizing:border-box}} #typora-sidebar{{background-color:var(--side-bar-bg-color,#{aside:06x})}} p{{margin:.8em 0}} a{{color:var(--primary-color,#{:06x})}} h1,h2,h3,h4,h5,h6{{font-family:'{}';line-height:1.3;color:#{:06x};margin:1em 0 .7em}} pre,code,kbd{{font-family:'{}',monospace;font-size:.91em;background:#{:06x};border-radius:3px}} pre{{padding:.8em;white-space:pre-wrap;border:1px solid #{:06x}}} img,svg,video{{max-width:100%}} table{{border-collapse:collapse;width:100%}} th,td{{padding:6px 12px;border:1px solid #{:06x}}} tr:nth-child(2n){{background:#{:06x}}} blockquote{{margin:0;padding-left:1em;border-left:4px solid #{:06x};color:#{:06x}}} .math-display,.diagram{{text-align:center;break-inside:avoid}} hr{{height:2px;border:0;background:#{:06x}}} .footnote-definition{{font-size:.85em}} .footnote-definition p{{display:inline}} .task-list-item{{list-style:none}}",
            self.fg,
            self.bg,
            self.body.replace(['\'', '<', '>'], ""),
            self.leading,
            self.width,
            self.accent,
            self.title.replace(['\'', '<', '>'], ""),
            self.head_color,
            self.code.replace(['\'', '<', '>'], ""),
            self.block,
            self.rule,
            self.rule,
            self.block,
            self.rule,
            mix(self.fg, self.bg, 0.43),
            self.rule,
            size = self.size,
            aside = self.aside
        );
        for (i, h) in self.heading.iter().enumerate() {
            s.push_str(&format!(
                "h{}{{font-size:{h}em;{}}}",
                i + 1,
                if i < self.head_rule {
                    "border-bottom:1px solid currentColor;padding-bottom:.25em"
                } else {
                    ""
                }
            ))
        }
        if self.name == "GitHub" {
            s.push_str("h1,h2,h3,h4,h5,h6{margin:1.1rem 0 1rem}h1,h2{line-height:1.22;border-bottom-color:#eee;padding-bottom:0} li+li{margin-top:.5em}");
        }
        s.push_str("th{text-align:left}");
        match self.name.as_str() {
            "Newsprint" => s.push_str("th,td{font-size:16px;line-height:24px;padding:4px 4px 4px 6px;border:none}th{text-transform:uppercase;background:#dadada}tbody tr:nth-child(2n){background:#e8e7e7}"),
            "Gothic" => s.push_str("th,td{color:#323232;font-size:.941176rem;line-height:1.4375;padding:10.5px 8px 3.5px;border:none;border-bottom:1px solid #ddd}tbody :where(tr:last-child) td{border-bottom:none}tr:nth-child(2n){background:transparent}"),
            "Pixyll" => s.push_str("th,td{color:#323232;font-size:.825rem;padding:8px 12px;line-height:1.4rem;border:none;border-bottom:1px solid #323232}th{line-height:1.45rem;border-bottom-width:2px}tbody :where(tr:last-child) td{border-bottom:none}tr:nth-child(2n){background:transparent}"),
            "Night" => s.push_str("th{color:#e3e3e3}th,td{padding:6px 11px;border-color:#474d55}tr:nth-child(2n){background:transparent}"),
            _ => s.push_str("th,td{border-color:#ddd}"),
        }
        if self.name == "Pixyll" {
            s.push_str("body{font-weight:300}h1,h2,h3,h4,h5,h6{font-weight:900}")
        }
        self.typography_css(&mut s);
        self.inline_css(&mut s);
        self.toc_css(&mut s);
        s.push_str(&self.diagram_css);
        s.push_str(&self.custom_css);
        s
    }
}

// Only follow local stylesheets within the themes directory. WebKit gets the
// text of the resulting stylesheet, never direct file-system access.
fn read_sheet(
    root: &Path,
    path: &Path,
    seen: &mut HashSet<std::path::PathBuf>,
    local: &mut local::LocalFiles,
) -> Option<String> {
    let path = path.canonicalize().ok()?;
    if !path.starts_with(root.canonicalize().ok()?)
        || path.extension()?.to_str()? != "css"
        || seen.len() >= 32
        || !seen.insert(path.clone())
        || path.metadata().ok()?.len() > 2_000_000
    {
        return None;
    }
    local.watch(&path);
    let source = local.embed_fonts(
        &root.canonicalize().ok()?,
        path.parent()?,
        &fs::read_to_string(&path).ok()?,
    );
    let mut rest = source.as_str();
    let mut out = String::new();
    while let Some((start, tail)) = rest.split_once("@import") {
        out.push_str(start);
        let Some((statement, tail)) = tail.split_once(';') else {
            return Some(out);
        };
        let statement = statement.trim();
        let url = statement
            .strip_prefix("url(")
            .and_then(|s| s.strip_suffix(')'))
            .unwrap_or(statement)
            .trim()
            .trim_matches(['"', '\'']);
        if !url.contains(':')
            && let Some(css) = read_sheet(root, &path.parent()?.join(url), seen, local)
        {
            out.push_str(&css);
            out.push('\n')
        }
        rest = tail;
    }
    out.push_str(rest);
    Some(out)
}
impl Theme {
    pub fn measure_request(&self, p: &Prefs, width: f32) -> Value {
        json!({"width":width.clamp(240.,6000.),"css":self.css(),"lang":p.tr("en","zh-CN")})
    }
    pub fn measured(&mut self, data: &Value, p: &Prefs) -> bool {
        if !data["#write"].is_object() {
            return false;
        }
        self.counters = counters::Counters::parse(&data["numbering"]);
        let number = |element: &str, attr: &str, fallback: f32| {
            data[element][attr]
                .as_f64()
                .map(|n| n as f32)
                .filter(|v| v.is_finite())
                .unwrap_or(fallback)
        };
        let get_color = |element: &str, attr: &str, default: u32| {
            data[element][attr].as_u64().map_or(default, |n| n as u32)
        };
        let family = |element: &str, default: &str| {
            data[element]["font-family"]
                .as_str()
                .map(font_value)
                .map(|name| self.local.alias(name))
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| default.into())
        };
        let pt = number("#write p", "font-size", self.size).clamp(9., 80.);
        if p.get("font").is_empty() {
            self.body = family("#write p", &self.body)
        } else {
            self.body = p.get("font").into()
        }
        self.size = if p.number("fontSize") == 0 {
            pt
        } else {
            (p.number("fontSize") as f32).clamp(9., 60.)
        };
        self.leading = (number("#write p", "line-height", 1.5 * pt) / pt).clamp(1., 4.);
        self.width = if p.number("width") > 0 {
            p.number("width") as f32
        } else {
            number("#write", "max-width", self.width)
        }
        .clamp(240., 6000.);
        self.side_padding =
            ((number("#write", "padding-left", 30.) + number("#write", "padding-right", 30.)) / 2.)
                .clamp(0., self.width * 0.37);
        self.top_padding = number("#write", "padding-top", 46.).clamp(0., 480.);
        self.fg = get_color("#write p", "color", self.fg);
        self.bg = get_color(
            "#write",
            "background-color",
            get_color(
                "body",
                "background-color",
                get_color("html", "background-color", self.bg),
            ),
        );
        self.code = family("#write pre", &self.code);
        self.inline_face = family("#write code", &self.code);
        self.inline_code.measure(&data["#write code"], pt, self.fg);
        self.highlight.measure(&data["#write mark"], pt, self.fg);
        self.link_underline = data["#write a"]["text-decoration-line"]
            .as_str()
            .is_some_and(|s| s.contains("underline"));
        self.mono_size =
            (number("#write pre", "font-size", pt * self.mono_size) / pt).clamp(0.6, 2.);
        self.block = get_color("#write pre", "background-color", self.block);
        self.inline = get_color("#write code", "background-color", self.inline);
        self.mark = get_color("#write mark", "background-color", self.mark);
        self.accent = get_color("#write a", "color", self.accent);
        self.toc_styles = Some(toc::Entry::measure(data, self, p));
        self.toc_spacing = data[".md-toc-content"].is_object().then(|| {
            ["top", "bottom"].map(|side| {
                [".md-toc", ".md-toc-content"]
                    .into_iter()
                    .map(|el| {
                        number(el, &format!("padding-{side}"), 0.)
                            + number(el, &format!("margin-{side}"), 0.)
                    })
                    .sum::<f32>()
                    .clamp(0., 240.)
            })
        });
        self.aside = get_color("#typora-sidebar", "background-color", self.aside);
        self.dark =
            (self.bg >> 16) * 299 + ((self.bg >> 8) & 255) * 587 + (self.bg & 255) * 114 < 128000;
        self.muted = mix(self.fg, self.bg, 0.43);
        self.quote = get_color("#write blockquote", "color", self.muted);
        let quote = "#write blockquote";
        self.quote_style.before =
            (number(quote, "margin-top", pt * 0.78) - pt * 0.78).clamp(0., 160.);
        self.quote_style.left = number(quote, "margin-left", 0.).clamp(0., 120.);
        self.quote_style.right = number(quote, "margin-right", 0.).clamp(0., 120.);
        self.quote_style.pad = number(quote, "padding-left", pt).clamp(0., 160.);
        self.quote_style.border = number(quote, "border-left-width", 4.).clamp(0., 16.);
        self.quote_style.color = get_color(quote, "border-left-color", self.rule);
        self.quote_style.italic = typography::is_italic(&data[quote]);
        if data[".md-diagram-panel-preview"]["text-align"].is_string() {
            self.diagram_align = typography::align(&data[".md-diagram-panel-preview"]);
        }
        self.align = typography::align(&data["#write p"]);
        self.justify = data["#write p"]["text-align"] == "justify";
        self.panel = if self.dark {
            mix(self.bg, 0xffffff, 0.055)
        } else {
            0xffffff
        };
        self.rule = get_color("#write hr", "background-color", mix(self.fg, self.bg, 0.83));
        self.lists[0].measure(data, pt, ["ul", "ul ul", "ul ul ul", "ul > li + li"]);
        self.lists[1].measure(data, pt, ["ol", "ol ol", "ol ol ol", "ol > li + li"]);
        for (n, sel) in ["ol", "ol ol", "ol ol ol"].iter().enumerate() {
            if let Some(style) = data[sel]["list-style-type"].as_str() {
                self.ordered[n] = style.into()
            }
        }
        for (n, sel) in ["ul", "ul ul", "ul ul ul"].iter().enumerate() {
            if let Some(style) = data[sel]["list-style-type"].as_str() {
                self.bullets[n] = style.into()
            }
        }
        let backgrounds = [
            ("th", "thead tr"),
            ("td", "tbody tr"),
            ("tbody tr:nth-child(2) td", "tbody tr:nth-child(2)"),
        ]
        .map(|(cell, row)| {
            get_color(
                cell,
                "background-color",
                get_color(
                    row,
                    "background-color",
                    get_color("table", "background-color", self.bg),
                ),
            )
        });
        let size = ["th", "td"].map(|sel| number(sel, "font-size", self.size).clamp(7., 90.));
        let leading = ["th", "td"]
            .map(|sel| number(sel, "line-height", self.leading * self.size).clamp(9., 160.));
        let edge = |cell: &str, side: &str| {
            let w = number(cell, &format!("border-{side}-width"), 0.).clamp(0., 16.);
            (w > 0.).then(|| {
                (
                    w,
                    get_color(cell, &format!("border-{side}-color"), self.rule),
                )
            })
        };
        let vertical = edge("td", "left").or_else(|| edge("td", "right"));
        let padding = |side: &str| number("td", &format!("padding-{side}"), 0.).clamp(0., 80.);
        let [left, right, top, bottom] = ["left", "right", "top", "bottom"].map(padding);
        self.table_style = Some(TableStyle {
            padding_x: (left + right) / 2.,
            padding_y: (top + bottom) / 2.,
            padding_shift: [(left - right) * 0.5, (top - bottom) * 0.5],
            rule: vertical.map(|v| v.1),
            rule_width: vertical.map_or(0., |v| v.0),
            horizontal: [
                edge("th", "top"),
                edge("th", "bottom").or_else(|| edge("td", "top")),
                edge("td", "bottom").or_else(|| edge("td", "top")),
                edge("tbody tr:last-child td", "bottom"),
            ],
            header: backgrounds[0],
            normal: backgrounds[1],
            alternate: backgrounds[2],
            colors: ["th", "td"].map(|sel| get_color(sel, "color", self.fg)),
            size,
            line: leading,
            uppercase: ["th", "td"].map(|sel| data[sel]["text-transform"] == "uppercase"),
            header_bold: data["th"]["font-weight"]
                .as_str()
                .and_then(|s| s.parse::<u16>().ok())
                .is_none_or(|n| n >= 550),
        });
        let done = &data[".task-list-done"];
        self.task_strike = done["text-decoration-line"]
            .as_str()
            .is_some_and(|v| v.contains("line-through"));
        self.task_color = done["color"]
            .as_u64()
            .map(|n| n as u32)
            .filter(|c| *c != self.fg);
        self.headers.clear();
        for (i, level) in self.heading.iter_mut().enumerate() {
            let tag = format!("h{}", i + 1);
            let px = number(&tag, "font-size", pt * *level).clamp(pt * 0.6, pt * 6.);
            *level = px / pt;
            self.headers.push(Heading {
                align: typography::align(&data[&tag]),
                case: match data[&tag]["text-transform"].as_str() {
                    Some("uppercase") => LetterCase::Upper,
                    Some("lowercase") => LetterCase::Lower,
                    _ => LetterCase::Original,
                },
                italic: typography::is_italic(&data[&tag]),
                rule_width: None,
                color: get_color(&tag, "color", self.head_color),
                face: family(&tag, &self.title),
                bold: data[&tag]["font-weight"]
                    .as_str()
                    .and_then(|s| s.parse::<u16>().ok())
                    .is_none_or(|n| n >= 550),
                line: (number(&tag, "line-height", px * 1.3) / px).clamp(1., 4.),
                rule: number(&tag, "border-bottom-width", 0.).clamp(0., 12.),
                rule_color: get_color(&tag, "border-bottom-color", self.rule),
                before: number(&tag, "margin-top", 0.).clamp(0., 300.),
                after: number(&tag, "margin-bottom", 0.).clamp(0., 300.),
                pad: number(&tag, "padding-bottom", 0.).clamp(0., 120.),
            });
        }
        true
    }
}

#[derive(Default)]
struct Registered(std::collections::BTreeMap<std::path::PathBuf, Option<crate::storage::Stamp>>);
impl gpui::Global for Registered {}
pub fn install_fonts(cx: &mut gpui::App) {
    if cx.has_global::<Registered>() {
        return;
    }
    let folder = crate::mac::resources().join("vendor/type");
    if let Ok(list) = fs::read_dir(folder) {
        let mut files: Vec<_> = list
            .flatten()
            .map(|file| file.path())
            .filter(|path| path.extension().is_some_and(|s| s == "woff2"))
            .collect();
        files.sort_unstable();
        let fonts = files
            .iter()
            .filter_map(|p| fs::read(p).ok())
            .map(std::borrow::Cow::Owned)
            .chain(
                (0..4)
                    .filter_map(crate::mac::adventor)
                    .map(std::borrow::Cow::Borrowed),
            )
            .collect();
        if let Err(error) = cx.text_system().add_fonts(fonts) {
            eprintln!("Cannot load theme fonts: {error}")
        }
    }
    cx.set_global(Registered::default());
}
