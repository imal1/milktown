use super::export_settings::Palette;
use super::*;

const DIAGRAM_KEYS: [&str; 5] = [
    "diagramAlign",
    "sequenceStyle",
    "mermaidTheme",
    "mermaidCurve",
    "mermaidNumbers",
];
const SMART_Y: f32 = 453.;

fn option(p: &Prefs, key: &str, id: &str) -> String {
    let tr = |en: &'static str, zh: &'static str| p.tr(en, zh);
    match (key, id) {
        ("codeLang", "") => tr("(None)", "（无）"),
        ("codeLang", "Last Used") => tr("Last Used", "上次使用"),
        ("smartMode", "Input") => tr("Convert on Input", "输入时转换"),
        ("smartMode", "Render") => tr("Convert on Rendering", "渲染时转换"),
        ("mathHTML", "SVG") => tr("Use Rendered SVG", "使用渲染后的 SVG"),
        ("mathHTML", "TeX") => tr("Use TeX Source", "使用 TeX 源码"),
        ("mathHTML", "MathML") => tr("Use MathML", "使用 MathML"),
        ("mathNumber", "None") => tr("No Auto Numbering", "不自动编号"),
        ("mathNumber", "All") => tr(
            "Auto Numbering for All Math Equations",
            "为所有公式自动编号",
        ),
        ("mathNumber", "AMS") => tr("AMS Style", "按 AMS 规则编号"),
        ("orderedStyle", "Increment") => "1. ⋯ 2. ⋯ 3. ⋯",
        ("orderedStyle", "One") => "1. ⋯ 1. ⋯ 1. ⋯",
        ("headingStyle", "atx") => "atx (#)",
        ("headingStyle", "setext") => "setext (=, -)",
        ("codeIndent", "0") => "Tab",
        ("exportBreak" | "preserve", "true") => tr(
            "Preserve whitespace and single line break",
            "保留空格和单个换行符",
        ),
        ("exportBreak" | "preserve", _) => tr("Ignore single line breaks", "忽略单个换行符"),
        ("codeApply", "Menu") => tr("Menu or Shortcut", "通过菜单或快捷键"),
        ("codeApply", "Markdown") => tr("Typing Markdown", "输入 Markdown 围栏"),
        _ => {
            return SETTINGS
                .iter()
                .find(|s| s.key == key)
                .and_then(|s| {
                    s.choices
                        .split('|')
                        .filter_map(|v| v.split_once('/'))
                        .find(|(k, _)| *k == id)
                })
                .map_or(id, |(a, b)| p.tr(a, b))
                .to_owned();
        }
    }
    .into()
}
fn menu_options(p: &Prefs, key: &str, prefix: &str) -> Vec<Choice> {
    let mut values = match key {
        "exportBreak" | "preserve" => vec!["true", "false"],
        "codeLang" => vec![
            "",
            "Last Used",
            "bash",
            "c",
            "cpp",
            "csharp",
            "css",
            "go",
            "html",
            "java",
            "javascript",
            "json",
            "markdown",
            "python",
            "ruby",
            "rust",
            "sql",
            "swift",
            "typescript",
            "xml",
            "yaml",
        ],
        _ => SETTINGS
            .iter()
            .find(|s| s.key == key)
            .map(|s| {
                s.choices
                    .split('|')
                    .map(|v| v.split('/').next().unwrap())
                    .collect()
            })
            .unwrap_or_default(),
    };
    if key == "codeLang" && !values.contains(&p.get(key)) {
        values.insert(2, p.get(key));
    }
    let mut items: Vec<_> = values
        .into_iter()
        .map(|v| {
            let mut entry = Choice::new(&format!("{prefix}:{key}:{v}"), &option(p, key, v), "");
            entry.checked = p.get(key) == v;
            entry
        })
        .collect();
    if key == "codeLang" {
        items.insert(
            2,
            Choice::new(
                "edit-code-language",
                p.tr("Other Language…", "其他语言…"),
                "",
            ),
        );
        items.insert(3, Choice::separator());
    }
    items
}

impl Editor {
    pub(super) fn markdown_popup(&mut self, key: &str) -> bool {
        if key == "remap" && self.prefs.on("strict") {
            return true;
        }
        if !matches!(
            key,
            "codeLang"
                | "codeApply"
                | "codeIndent"
                | "smartMode"
                | "orderedStyle"
                | "headingStyle"
                | "mathHTML"
                | "mathNumber"
        ) {
            return false;
        }
        let entries = menu_options(&self.prefs, key, "set");
        self.popup(entries, (self.screen.w - 262., self.mouse.1));
        true
    }
    pub(super) fn diagram_command(&mut self, action: &str) {
        match action {
            "show" if self.overlay.dialog.is_none() => {
                let padding = self.prefs.get("ganttPad").to_owned();
                self.prompt("diagram-options", "", "", &[("", &padding)], "", "");
                self.overlay.dialog.as_mut().unwrap().diagram_options =
                    Some(Box::new(self.prefs.clone()));
                self.field = None;
            }
            _ => {
                let Some(draft) = self
                    .overlay
                    .dialog
                    .as_mut()
                    .and_then(|d| d.diagram_options.as_deref_mut())
                else {
                    return;
                };
                if action == "mermaidNumbers" {
                    draft.set(action, !draft.on(action));
                    return;
                }
                if let Some((key, v)) = action.split_once(':') {
                    if DIAGRAM_KEYS.contains(&key)
                        && menu_options(draft, key, "diagram")
                            .iter()
                            .any(|o| o.id == format!("diagram:{action}"))
                    {
                        draft.set(key, v);
                    }
                } else if DIAGRAM_KEYS.contains(&action) {
                    let entries = menu_options(draft, action, "diagram");
                    self.popup(entries, (self.screen.w / 2. + 10., self.mouse.1));
                }
            }
        }
    }
    pub(super) fn save_diagram_options(
        &mut self,
        draft: &Prefs,
        padding: usize,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for key in DIAGRAM_KEYS {
            self.prefs.set(key, draft.get(key));
        }
        self.prefs.set("ganttPad", padding);
        self.apply_prefs(w, cx);
    }
    pub(super) fn diagram_sheet(&mut self, b: &mut Brush) {
        let c = Palette::new(self.theme.dark);
        let Some(p) = self
            .overlay
            .dialog
            .as_ref()
            .and_then(|d| d.diagram_options.as_deref())
        else {
            return;
        };
        let width = (self.screen.w - 34.).min(422.);
        let r = Rect::new((self.screen.w - width) * 0.5, 30., width, 308.);
        self.overlay.box_rect = r;
        self.hits.clear();
        b.alpha(self.screen, 0, 28);
        b.shadow(r, 8., 64);
        b.round(r, 8., c.field);
        b.label_with(
            Rect::new(r.x, r.y + 13., width, 27.),
            p.tr("Diagram Options", "图表选项"),
            15.,
            c.fg,
            true,
            1,
        );
        for (i, key) in DIAGRAM_KEYS.into_iter().enumerate() {
            let row = Rect::new(r.x + 26., r.y + 49. + i as f32 * 32., width - 52., 24.);
            let label = SETTINGS
                .iter()
                .find(|s| s.key == key)
                .map_or("", |s| p.tr(s.en, s.zh));
            if key == "mermaidNumbers" {
                c.checkbox(b, row, p.on(key), false);
                b.label(row.slide(20., 0.), label, 13., c.fg);
            } else {
                b.label(
                    Rect::new(row.x, row.y, row.w * 0.5, row.h),
                    label,
                    13.,
                    c.fg,
                );
                c.dropdown(
                    b,
                    Rect::new(row.x + row.w * 0.5, row.y + 3., row.w * 0.5, 18.),
                    &option(p, key, p.get(key)),
                );
            }
            self.hits.push(Hit {
                r: row,
                id: format!("diagram:{key}"),
            });
        }
        let row = Rect::new(r.x + 26., r.y + 209., width - 52., 24.);
        let valid = self.fields[FIRST]
            .value()
            .trim()
            .parse::<usize>()
            .is_ok_and(|n| n <= 1000);
        b.label(row, p.tr("Gantt Left Padding", "甘特图左侧留白"), 13., c.fg);
        b.label(
            Rect::new(row.right() - 88., row.y, 94., 24.),
            "px  (0–1000)",
            12.,
            if valid { c.muted } else { 0xd83533 },
        );
        self.draw_field(
            b,
            FIRST,
            Rect::new(row.x + row.w * 0.5, row.y, 75., 24.),
            "75",
        );
        for (id, label, x) in [
            ("cancel", self.tr("Cancel", "取消"), r.right() - 186.),
            ("accept", self.tr("OK", "好"), r.right() - 100.),
        ] {
            let btn = Rect::new(x, r.bottom() - 47., 75., 24.);
            let primary = id == "accept";
            let fill = if primary {
                if valid { c.accent } else { c.off }
            } else if self.hover == id {
                c.hover
            } else {
                c.field
            };
            b.stroke(btn, 4., fill, if primary { fill } else { c.border }, 0.75);
            b.center(btn, label, 13., if primary { 0xffffff } else { c.fg });
            if valid || !primary {
                self.hit(btn, id)
            }
        }
    }
}

impl Palette {
    pub(super) fn checkbox(&self, b: &mut Brush, r: Rect, on: bool, disabled: bool) {
        let btn = Rect::new(r.x, r.y + (r.h - 12.) * 0.5, 12., 12.);
        if on && !disabled {
            b.round(btn, 2.65, self.accent);
            b.icon(btn.inset(0.55), "checkmark", 10., 0xffffff);
        } else {
            b.stroke(
                btn,
                2.65,
                if disabled { self.bg } else { self.field },
                mix(self.field, self.border, if disabled { 0.25 } else { 0.66 }),
                0.85,
            );
            if on {
                b.icon(btn, "checkmark", 10., self.off);
            }
        }
    }
}

impl Editor {
    pub(super) fn markdown_settings(&mut self, b: &mut Brush, side: f32) {
        let w = self.screen.w;
        let h = self.screen.h;
        self.settings_max = (SMART_Y + 859. - h).max(0.);
        self.settings_scroll = self.settings_scroll.min(self.settings_max);
        let top = -self.settings_scroll;
        let s = top + SMART_Y;
        let left = side + 25.;
        let x = left + 16.;
        let end = w - 30.;
        let c = Palette::new(self.theme.dark);
        let p = &self.prefs;
        let tr = |en: &'static str, zh: &'static str| p.tr(en, zh);
        let blue = if self.theme.dark { 0xaeccff } else { 0x505795 };
        let area = Rect::new(side + 1., 0., w - side - 1., h);
        b.clip(area, |b| {
            let mut hits = Vec::new();
            let mut h1 = |b: &mut Brush, y: f32, title: &str, key: &str, offset: f32| {
                b.bold(
                    Rect::new(left, y - 12., w - left - 15., 24.),
                    title,
                    13.35,
                    c.fg,
                );
                if !key.is_empty() {
                    let r = Rect::new(left + offset, y - 11., 95., 22.);
                    b.label(r, tr("Learn More...", "了解更多…"), 12., blue);
                    hits.push(Hit {
                        r,
                        id: format!("help:{key}"),
                    });
                }
            };
            b.label(
                Rect::new(left, top + 22., w - left - 16., 24.),
                tr(
                    "Reload open documents to apply syntax changes.",
                    "语法设置将在文稿重新载入后生效。",
                ),
                12.,
                blue,
            );
            h1(b, top + 75., tr("Syntax Preference", "语法偏好"), "", 0.);
            b.label(
                Rect::new(
                    left + if p.zh() { 69. } else { 131. },
                    top + 64.,
                    w - left - 153.,
                    24.,
                ),
                tr(
                    "For headings and lists created with menus or while typing",
                    "用于在编辑器中创建的标题和列表",
                ),
                12.,
                blue,
            );
            h1(b, top + 248., tr("Syntax Support", "语法支持"), "", 0.);
            h1(
                b,
                s + 17.,
                tr("Smart Punctuation", "智能标点"),
                "smartMode",
                if p.zh() { 69. } else { 133. },
            );
            h1(b, s + 161., tr("Code Fences", "代码块"), "", 0.);
            h1(
                b,
                s + 360.,
                tr("Math", "数学公式"),
                "mathNumber",
                if p.zh() { 69. } else { 44. },
            );
            h1(
                b,
                s + 601.,
                tr("Whitespace / Line Break", "空格与换行"),
                "preserve",
                if p.zh() { 83. } else { 166. },
            );
            h1(b, s + 753., tr("More Options", "更多选项"), "", 0.);
            let hint = Rect::new(x + 147., top + 105., 115., 22.);
            b.label(hint, tr("Learn More...", "了解更多…"), 12., blue);
            hits.push(Hit {
                r: hint,
                id: "help:strict".into(),
            });
            let diagrams = Rect::new(end - 157., top + 420.5, 114., 24.);
            b.label(
                Rect::new(x + 81., top + 420.5, diagrams.x - x - 82., 24.),
                tr(
                    "(Sequence, Flowchart and Mermaid)",
                    "（时序图、流程图和 Mermaid）",
                ),
                12.,
                blue,
            );
            b.stroke(
                diagrams,
                3.,
                if self.hover == "diagram:show" {
                    c.hover
                } else {
                    c.field
                },
                c.border,
                0.9,
            );
            b.center(diagrams, tr("Diagram Options", "图表选项"), 12., c.fg);
            hits.push(Hit {
                r: diagrams,
                id: "diagram:show".into(),
            });
            for (key, y, title) in [
                ("strict", top + 116.5, tr("Strict Mode", "严格模式")),
                (
                    "autoLinks",
                    top + 274.5,
                    tr(
                        "Auto Links (e.g: https://typora.io)",
                        "自动链接（如 https://typora.io）",
                    ),
                ),
                (
                    "math",
                    top + 300.5,
                    tr(r"Inline Math  (e.g: $\LaTeX$)", r"内联公式（如 $\LaTeX$）"),
                ),
                (
                    "sub",
                    top + 326.5,
                    tr("Subscript    (e.g: H~2~O)", "下标（如 H~2~O）"),
                ),
                (
                    "sup",
                    top + 352.5,
                    tr("Superscript (e.g: X^2^)", "上标（如 X^2^）"),
                ),
                (
                    "highlight",
                    top + 378.5,
                    tr("Highlight     (e.g: ==key==)", "高亮（如 ==关键字==）"),
                ),
                ("diagrams", top + 432., tr("Diagrams", "图表")),
                (
                    "alerts",
                    top + 404.5,
                    tr("Github Style Alert", "GitHub 风格警告框"),
                ),
                ("smartQuotes", s + 70., tr("Smart Quotes", "智能引号")),
                (
                    "smartDash",
                    s + 96.,
                    tr("Smart Dashes", "智能破折号与省略号"),
                ),
                (
                    "remap",
                    s + 122.,
                    tr("Remap Unicode Punctuation on Parse", "解析时映射全角标点"),
                ),
                (
                    "codeNumbers",
                    s + 188.,
                    tr("Display line numbers for code fences", "显示代码块行号"),
                ),
                ("codeWrap", s + 214., tr("Auto wrap long lines", "自动换行")),
                (
                    "codeAutoTab",
                    s + 240.,
                    tr(
                        "Use Shift+Tab to auto indent selected code",
                        "使用 Shift+Tab 自动缩进选中的代码",
                    ),
                ),
                (
                    "math",
                    s + 387.,
                    tr(r"Inline Math  (e.g: $\LaTeX$)", r"内联公式（如 $\LaTeX$）"),
                ),
                (
                    "latexDelimiters",
                    s + 413.,
                    tr(
                        r"LaTeX Math Delimiter \( \) \[ \]",
                        r"LaTeX 数学定界符 \( \) \[ \]",
                    ),
                ),
                (
                    "codeMath",
                    s + 439.,
                    tr(
                        "Code Block Math  (```math code block)",
                        "代码块数学公式（```math 代码块）",
                    ),
                ),
                (
                    "mathLines",
                    s + 465.,
                    tr(
                        "Apply Line Break at \\\\ and \\newline",
                        "在 \\\\ 和 \\newline 处换行",
                    ),
                ),
                (
                    "physics",
                    s + 491.,
                    tr("Enable physics package", "启用 physics 包"),
                ),
                (
                    "firstIndent",
                    s + 627.,
                    tr("Indent first line of paragraphs", "段落首行缩进"),
                ),
                ("showBr", s + 654., tr("Visible <br/>", "显示 <br/>")),
                (
                    "mathPreview",
                    s + 779.,
                    tr("Preview inline math while typing", "输入时预览行内公式"),
                ),
                (
                    "legacyMath",
                    s + 805.,
                    tr("Use legacy inline math parsing", "兼容旧版行内公式"),
                ),
                (
                    "emoji",
                    s + 831.,
                    tr("Emoji (e.g: :smile:)", "表情符号（如 :smile:）"),
                ),
            ] {
                if y < -13. || y > h + 13. {
                    continue;
                }
                let disabled = key == "remap" && p.on("strict");
                let x = if key == "showBr" { x + 117. } else { x };
                let width = match key {
                    "diagrams" => 81.,
                    "strict" => 146.,
                    _ => end - x - 8.,
                };
                let r = Rect::new(x, y - 13., width, 26.);
                c.checkbox(b, r, p.on(key), disabled);
                b.label(
                    Rect::new(x + 20., r.y, width - 20., 26.),
                    title,
                    13.,
                    if disabled {
                        mix(c.muted, c.field, 0.23)
                    } else {
                        c.fg
                    },
                );
                if !disabled {
                    hits.push(Hit {
                        r,
                        id: format!("pref:{key}"),
                    });
                }
            }
            b.label(
                Rect::new(x, s + 642., 113., 24.),
                tr("When Writing", "编辑时"),
                12.,
                c.fg,
            );
            for (key, y, title, label_width, right) in [
                (
                    "headingStyle",
                    top + 145.5,
                    tr("Heading Style", "标题样式"),
                    148.,
                    w - 55.5,
                ),
                (
                    "bullet",
                    top + 176.5,
                    tr("Unordered List", "无序列表"),
                    148.,
                    w - 55.5,
                ),
                (
                    "orderedStyle",
                    top + 207.5,
                    tr("Ordered List", "有序列表"),
                    148.,
                    w - 55.5,
                ),
                ("smartMode", s + 44., "", 0., w - 41.),
                (
                    "codeIndent",
                    s + 267.,
                    tr("Indent Size for Code", "代码缩进宽度"),
                    225.,
                    end,
                ),
                (
                    "codeLang",
                    s + 294.,
                    tr("Default Code Language", "默认代码语言"),
                    225.,
                    end,
                ),
                (
                    "codeApply",
                    s + 321.,
                    tr("Apply Default Code Language When", "应用默认语言的时机"),
                    225.,
                    end,
                ),
                (
                    "mathNumber",
                    s + 537.,
                    tr("Auto Numbering Math Equations", "公式自动编号"),
                    249.,
                    w - 43.,
                ),
                (
                    "mathHTML",
                    s + 564.,
                    tr(
                        "When copy / export as HTML (without style)",
                        "复制或导出无样式 HTML 时",
                    ),
                    249.,
                    w - 43.,
                ),
                ("preserve", s + 683., "", 117., w - 88.),
                (
                    "exportBreak",
                    s + 715.,
                    tr("Export / Print", "导出 / 打印"),
                    117.,
                    w - 88.,
                ),
            ] {
                if y < -13. || y > h + 13. {
                    continue;
                }
                let field = x + f32::min(label_width, (right - x - 115.).max(0.));
                b.label(Rect::new(x, y - 12., field - x, 24.), title, 12., c.fg);
                let r = Rect::new(
                    field,
                    if key == "smartMode" { y - 9. } else { y - 8. },
                    right - field + 0.5,
                    18.,
                );
                let label = option(p, key, p.get(key));
                if matches!(key, "headingStyle" | "orderedStyle" | "bullet") {
                    let field = Rect::new(field, y - 15., r.w, 30.);
                    b.stroke(field, 6., mix(c.bg, c.fg, 0.05), c.field, 0.95);
                    b.label(
                        Rect::new(field.x + 8., y - 13.5, r.w - 30., 24.),
                        &label,
                        12.,
                        c.fg,
                    );
                    b.icon(
                        Rect::new(field.right() - 19., y - 10., 14., 20.),
                        "chevron.up.chevron.down",
                        11.,
                        c.fg,
                    );
                } else if key == "codeLang" {
                    b.stroke(
                        Rect::new(field, y - 13., r.w + 1., 24.),
                        0.,
                        c.field,
                        c.border,
                        0.9,
                    );
                    b.label(
                        Rect::new(field + 9., r.y - 2., r.w - 14., 18.),
                        &label,
                        12.,
                        if p.get(key).is_empty() { c.off } else { c.fg },
                    );
                } else {
                    c.dropdown(b, r, &label);
                }
                let prefix = if matches!(key, "preserve" | "exportBreak") {
                    "line-break"
                } else {
                    "pref"
                };
                hits.push(Hit {
                    r: Rect::new(x, y - 12., right - x, 24.),
                    id: format!("{prefix}:{key}"),
                });
            }
            for (key, y) in [
                ("strict", top + 116.),
                ("autoLinks", top + 275.),
                ("smartMode", s + 44.),
                ("smartQuotes", s + 70.),
                ("remap", s + 122.),
                ("codeAutoTab", s + 240.),
                ("mathLines", s + 465.),
                ("physics", s + 491.),
                ("mathNumber", s + 537.),
                ("mathHTML", s + 564.),
                ("firstIndent", s + 627.),
            ] {
                let r = Rect::new(
                    w - 36.,
                    y - 12. - f32::from(u8::from(matches!(key, "mathNumber" | "mathHTML"))),
                    24.,
                    24.,
                );
                b.icon(r, "questionmark.circle", 15., c.muted);
                hits.push(Hit {
                    r,
                    id: format!("help:{key}"),
                });
            }
            self.hits.extend(
                hits.into_iter()
                    .filter(|hit| hit.r.bottom() > 0. && hit.r.y < h),
            );
        });
        if self.settings_max > 0.
            && let Some(opacity) = self.scrollbar_opacity(w)
        {
            let thumb = h * h / (h + self.settings_max);
            b.round(
                Rect::new(
                    w - 7.,
                    self.settings_scroll * (h - thumb) / self.settings_max,
                    4.,
                    thumb,
                ),
                2.,
                mix(c.bg, c.fg, 0.28 * opacity),
            );
        }
    }
    pub(super) fn line_break_choices(&mut self, key: &str) {
        if matches!(key, "preserve" | "exportBreak") {
            self.popup(
                menu_options(&self.prefs, key, "set"),
                (self.screen.w - 344., self.mouse.1),
            );
        }
    }
}
