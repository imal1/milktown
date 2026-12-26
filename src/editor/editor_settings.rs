use super::export_settings::Palette;
use super::*;

impl Editor {
    pub(super) fn editor_settings(&mut self, b: &mut Brush, side: f32) {
        let w = self.screen.w;
        let h = self.screen.h;
        let left = side + 25.;
        let x = left + 16.;
        let end = w - 17.;
        self.settings_max = (858. - h).max(0.);
        self.settings_scroll = self.settings_scroll.min(self.settings_max);
        let top = -self.settings_scroll;
        let c = Palette::new(self.theme.dark);
        let p = &self.prefs;
        let tr = |en: &'static str, zh: &'static str| p.tr(en, zh);
        let blue = if self.theme.dark { 0xaeccff } else { 0x505795 };
        let area = Rect::new(side + 1., 0., w - side - 1., h);
        let mut hits = Vec::new();
        b.clip(area, |b| {
            b.label(
                Rect::new(left, top + 23., end - left, 22.),
                tr(
                    "Preferences take effect as you edit.",
                    "设置会在编辑时生效。",
                ),
                12.,
                blue,
            );
            for (y, label) in [
                (75., tr("Indent Size on Save", "存储时的缩进宽度")),
                (199., tr("Auto Pair", "自动配对")),
                (291., tr("Auto Complete", "自动补全")),
                (357., tr("Live Rendering", "实时渲染")),
                (423., tr("Default Copy Behavior", "默认复制行为")),
                (530., tr("Typewriter Mode", "打字机模式")),
                (648., tr("Spelling and Grammar", "拼写和语法")),
                (790., tr("Editing", "编辑")),
            ] {
                b.bold(
                    Rect::new(left, top + y - 12., end - left, 24.),
                    label,
                    13.35,
                    c.fg,
                );
            }
            let caption = left + if p.zh() { 123. } else { 137. };
            b.label(
                Rect::new(caption, top + 64., end - caption, 22.),
                tr(
                    "only apply to quotes and lists created from menu bar or",
                    "应用于通过菜单或混合视图创建的引用和列表。",
                ),
                12.,
                blue,
            );
            if !p.zh() {
                b.label(
                    Rect::new(left, top + 78., 120., 22.),
                    "hybrid view",
                    12.,
                    blue,
                );
            }
            b.label(
                Rect::new(left + if p.zh() { 97. } else { 155. }, top + 412., 66., 22.),
                "( ⌘C )",
                12.,
                blue,
            );
            let menu = Rect::new(x, top + 104.5, 63.5, 18.);
            c.dropdown(
                b,
                menu,
                if p.get("indent") == "0" {
                    "Tab"
                } else {
                    p.get("indent")
                },
            );
            hits.push(Hit {
                r: menu,
                id: "pref:indent".into(),
            });
            let preview = Rect::new(
                left + (end - left) * 0.48 + 0.25,
                top + 100.,
                (end - left) * 0.52 + 0.75,
                74.,
            );
            b.stroke(
                preview,
                0.,
                if self.theme.dark { 0x262629 } else { 0xf5f5f5 },
                c.fg,
                1.,
            );
            let indent = p.indent_size(false);
            let step = " ".repeat(if indent == 0 { 4 } else { indent });
            let pad = if p.on("prettyIndent") { "   " } else { &step };
            let example = [
                "> Quote".to_owned(),
                "- List item".to_owned(),
                format!("{step}1. sub-bullet"),
                format!("{step}{pad}line2"),
            ];
            for (i, line) in example.iter().enumerate() {
                b.label_face(
                    Rect::new(
                        preview.x + 9.5,
                        preview.y + 2. + i as f32 * 18.,
                        preview.w - 14.,
                        18.,
                    ),
                    line,
                    12.,
                    c.fg,
                    gpui::font("Courier"),
                    0,
                );
            }
            for (key, y, label) in [
                ("prettyIndent", 146., tr("Pretty indentation", "整齐缩进")),
                (
                    "pair",
                    225.,
                    tr("Auto pair brackets and quotes", "自动配对括号与引号"),
                ),
                (
                    "pairMarkdown",
                    251.,
                    tr(
                        "Auto pair common Markdown syntax",
                        "自动配对常用 Markdown 标记",
                    ),
                ),
                (
                    "emojiComplete",
                    317.,
                    tr("Enable autocomplete for Emojis", "启用表情符号自动补全"),
                ),
                (
                    "sourceOnFocus",
                    383.,
                    tr(
                        "Display source for simple blocks (including headings, etc.) on focus",
                        "聚焦时显示标题、列表和引用等块的源码",
                    ),
                ),
                (
                    "copySource",
                    449.,
                    tr(
                        "Copy Markdown source as plain text",
                        "将 Markdown 源码复制为纯文本",
                    ),
                ),
                (
                    "copyLine",
                    474.,
                    tr(
                        "Copy or cut the whole lines that have cursors on them, if there is no",
                        "没有选区时复制或剪切光标所在的整行",
                    ),
                ),
                (
                    "typewriter",
                    556.,
                    tr("Start in Typewriter Mode", "启动时开启打字机模式"),
                ),
                (
                    "centerCaret",
                    582.,
                    tr(
                        "Always keep caret in middle of screen in Typewriter Mode",
                        "打字机模式下始终将光标保持在屏幕中央",
                    ),
                ),
                (
                    "focus",
                    608.,
                    tr("Start in Focus Mode", "启动时开启专注模式"),
                ),
                (
                    "spell",
                    674.,
                    tr("Check spelling while typing", "输入时检查拼写"),
                ),
                (
                    "grammar",
                    700.,
                    tr("Check grammar with spelling", "检查拼写时检查语法"),
                ),
                (
                    "autocorrect",
                    726.,
                    tr("Correct spelling automatically", "自动纠正拼写"),
                ),
                (
                    "textReplacement",
                    752.,
                    tr("Use system text replacements", "使用系统文本替换"),
                ),
                (
                    "autoIndent",
                    816.,
                    tr("Auto indent on Return", "换行时自动缩进"),
                ),
                (
                    "ctrlLink",
                    842.,
                    tr("Require ⌘ to open links", "按住 ⌘ 点击链接"),
                ),
            ] {
                let y = top + y;
                if y < -34. || y > h + 13. {
                    continue;
                }
                let width = if key == "prettyIndent" {
                    preview.x - x - 7.
                } else {
                    end - x
                };
                let mut r = Rect::new(x, y - 13., width, 26.);
                c.checkbox(
                    b,
                    if y < top + 470. { r.slide(0., 0.5) } else { r },
                    p.on(key),
                    false,
                );
                b.label(Rect::new(x + 20., r.y, width - 20., r.h), label, 13., c.fg);
                if key == "copyLine" && !p.zh() {
                    b.label(
                        Rect::new(x + 20., r.y + 16., width - 20., r.h),
                        "selection.",
                        13.,
                        c.fg,
                    );
                    r.h += 16.;
                }
                hits.push(Hit {
                    r,
                    id: format!("pref:{key}"),
                });
            }
        });
        self.hits.extend(
            hits.into_iter()
                .filter(|hit| hit.r.bottom() > 0. && hit.r.y < h),
        );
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
}
