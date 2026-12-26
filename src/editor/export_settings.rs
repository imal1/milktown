use super::*;
use crate::{export::profiles, settings::Setting};

#[derive(Default)]
pub(super) struct ExportPane {
    selected: String,
    template: String,
    pub list: Rect,
    pub scroll: f32,
    pub max: f32,
}
fn setting(key: &str) -> Option<&'static Setting> {
    SETTINGS.iter().find(|s| s.group == 4 && s.key == key)
}
fn paper_fields(p: &Prefs) -> (&str, &str) {
    p.get("paperSize")
        .split_once(['×', 'x', 'X', '*'])
        .map(|(x, y)| (x.trim(), y.trim()))
        .unwrap_or(("210", "297"))
}
fn value<'a>(p: &'a Prefs, key: &str) -> &'a str {
    match key {
        "paperWidth" => paper_fields(p).0,
        "paperHeight" => paper_fields(p).1,
        _ => p.get(key),
    }
}
fn export_option(p: &Prefs, key: &str, name: &str) -> String {
    match (key, name) {
        ("markdownSpec", "markdown") => "Pandoc Markdown".into(),
        ("markdownSpec", "commonmark") => "CommonMark".into(),
        ("markdownSpec", "gfm") => "GitHub Flavored Markdown".into(),
        ("markdownSpec", "commonmark_x") => "CommonMark + Pandoc".into(),
        ("markdownSpec", "markdown_strict") => p.tr("Original Markdown", "原始 Markdown").into(),
        ("markdownSpec", "markdown_mmd") => "MultiMarkdown".into(),
        ("markdownSpec", "markdown_phpextra") => "PHP Markdown Extra".into(),
        ("markdownSpec", "markdown_github") => "GitHub Markdown (legacy)".into(),
        ("markdownEol", "native") => p
            .tr("Auto (based on current OS)", "自动（根据当前操作系统）")
            .into(),
        ("markdownEol", "lf") => "LF (macOS / Linux)".into(),
        ("markdownEol", "crlf") => "CRLF (Windows)".into(),
        ("markdownIndent", "preserve") => p.tr("Preserve tabs", "保留制表符").into(),
        ("markdownIndent", "custom") => p.tr("Custom…", "自定义…").into(),
        ("markdownIndent", _) => {
            if p.zh() {
                format!("每个制表符 {name} 个空格")
            } else {
                format!("{name} spaces per tab")
            }
        }
        ("markdownLocation", "block") => p
            .tr("End of current (top-level) block", "当前顶级块末尾")
            .into(),
        ("markdownLocation", "section") => p.tr("End of current section", "当前章节末尾").into(),
        ("markdownLocation", "document") => p.tr("End of document", "文档末尾").into(),
        _ => name.into(),
    }
}
fn limits(key: &str) -> (f64, f64) {
    match key {
        "paperWidth" | "paperHeight" => (50., 1200.),
        "imageWidth" => (128., 8000.),
        "imageFont" => (8., 128.),
        "markdownIndent" => (1., 32.),
        "markdownColumns" => (1., 10000.),
        _ => (0., 300.),
    }
}
impl Editor {
    fn current_export(&self) -> Prefs {
        self.prefs.scoped(&self.export_pane.selected)
    }
    fn write_export(&mut self, key: &str, v: &str) {
        let id = &self.export_pane.selected;
        if id.is_empty() {
            self.prefs.set(key, v);
        } else {
            self.prefs.set(&format!("export.{id}.{key}"), v);
        }
    }
    fn preset_set(&mut self, key: &str, v: &str, w: &mut Window, cx: &mut Context<Self>) {
        if matches!(key, "paperWidth" | "paperHeight")
            || (key == "markdownIndent" && v != "preserve")
            || setting(key).is_some_and(|s| s.choices == "number")
        {
            let (min, max) = limits(key);
            let Ok(number) = v.trim().parse::<f64>() else {
                self.notify(self.tr("Enter a number", "请输入数字"));
                return;
            };
            if !(min..=max).contains(&number) {
                self.notify(format!(
                    "{}  {min} – {max}",
                    self.tr("Valid range", "有效范围")
                ));
                return;
            }
            let n = if key.starts_with("margin") || key.starts_with("paper") {
                number
            } else {
                number.round()
            }
            .to_string();
            if matches!(key, "paperWidth" | "paperHeight") {
                let p = self.current_export();
                let (x, y) = paper_fields(&p);
                let size = if key == "paperWidth" {
                    format!("{n} × {y}")
                } else {
                    format!("{x} × {n}")
                };
                self.write_export("paperSize", &size);
                self.write_export("page", "Custom")
            } else {
                self.write_export(key, &n);
            }
        } else if setting(key).is_some() {
            self.write_export(key, v);
        } else {
            return;
        }
        self.apply_prefs(w, cx);
    }
    pub(super) fn preset_path(
        &mut self,
        id_key: &str,
        path: &Path,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some((id, key)) = id_key.split_once(':')
            && id == self.export_pane.selected
        {
            self.preset_set(key, &path.to_string_lossy(), w, cx)
        }
    }
    fn preset_prompt(&mut self, id: &str, label: &str, body: &str, text: &str) {
        self.prompt(id, label, body, &[("", text)], self.tr("OK", "确定"), "")
    }
    fn select_preset(&mut self, id: &str, entries: &[profiles::Profile]) {
        if !id.is_empty() && !entries.iter().any(|e| e.id == id) {
            return;
        }
        self.export_pane.selected = id.into();
        self.settings_scroll = 0.;
        self.field = None;
        let y = entries
            .iter()
            .position(|p| p.id == id)
            .map_or(0., profile_top);
        let list = &mut self.export_pane;
        list.scroll = list.scroll.max(y + 23. - list.list.h).min(y).max(0.);
    }
    fn modify_preset(&mut self, op: &str, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(next) = profiles::modify(&mut self.prefs, &self.export_pane.selected, op) {
            self.select_preset(&next, &profiles::list(&self.prefs));
            self.apply_prefs(w, cx);
        }
    }
    pub(super) fn preset_accept(
        &mut self,
        id: &str,
        s: &str,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(key) = id.strip_prefix("preset-field:") {
            self.preset_set(key, s, w, cx);
            return;
        }
        match id {
            "preset-template" => {
                if let Some(t) = profiles::templates().find(|t| t.kind == self.export_pane.template)
                {
                    let name = t.default_label(&self.prefs);
                    self.preset_prompt(
                        "preset-create",
                        self.tr("Name the export item", "为导出项命名"),
                        t.title(&self.prefs),
                        &name,
                    )
                }
            }
            "preset-rename" | "preset-create" => {
                let current = (id == "preset-rename").then_some(self.export_pane.selected.as_str());
                match profiles::rename_or_add(
                    &mut self.prefs,
                    current,
                    &self.export_pane.template,
                    s,
                ) {
                    Ok(choice) => {
                        self.select_preset(&choice, &profiles::list(&self.prefs));
                        self.apply_prefs(w, cx)
                    }
                    Err(message) => {
                        self.preset_prompt(id, self.tr("Export Item", "导出项"), &message, s)
                    }
                }
            }
            "preset-remove" => self.modify_preset("remove", w, cx),
            _ => (),
        }
    }
    pub(super) fn preset_action(&mut self, action: &str, w: &mut Window, cx: &mut Context<Self>) {
        let (op, arg) = action.split_once(':').unwrap_or((action, ""));
        let id = self.export_pane.selected.clone();
        let p = self.current_export();
        let list = profiles::list(&self.prefs);
        match op {
            "select" => self.select_preset(arg, &list),
            "up" | "down" => self.modify_preset(op, w, cx),
            "add" => {
                self.export_pane.template = "pdf".into();
                self.prompt("preset-template", "", "", &[], "", "")
            }
            "templates" => {
                let items = profiles::templates()
                    .map(|t| {
                        let mut c = Choice::new(
                            &format!("preset:template:{}", t.kind),
                            if t.kind == "pdf" {
                                "PDF (WebKit)"
                            } else {
                                t.title(&p)
                            },
                            "",
                        );
                        c.checked = t.kind == self.export_pane.template;
                        c
                    })
                    .collect();
                self.popup(items, ((self.screen.w - 235.) / 2., 142.))
            }
            "template" if profiles::templates().any(|t| t.kind == arg) => {
                self.export_pane.template = arg.into();
                self.overlay.popup = None
            }
            "remove" | "rename" => {
                let Some(t) = list.iter().skip(4).find(|e| e.id == id) else {
                    return;
                };
                if op == "remove" {
                    self.prompt(
                        "preset-remove",
                        self.tr("Remove this export item?", "移除此导出项？"),
                        t.title(&p),
                        &[],
                        self.tr("Remove", "移除"),
                        "",
                    )
                } else {
                    self.preset_prompt(
                        "preset-rename",
                        self.tr("Rename Export Item", "重命名导出项"),
                        "",
                        t.title(&p),
                    )
                }
            }
            "browse" => self.spawn_job(
                w,
                &format!("preset-file:{id}:{arg}"),
                "openPanel",
                json!({"folder":arg=="exportDirectory"}),
            ),
            "choose" => {
                if let Some((key, v)) = arg.split_once(':') {
                    if key == "markdownIndent" && v == "custom" {
                        self.preset_prompt(
                            "preset-field:markdownIndent",
                            self.tr("Tab Width", "制表符宽度"),
                            "1 – 32",
                            if p.get(key) == "preserve" {
                                "4"
                            } else {
                                p.get(key)
                            },
                        )
                    } else {
                        self.preset_set(key, v, w, cx)
                    }
                }
            }
            "increment" | "decrement" => {
                let n = value(&p, arg).parse::<f64>().unwrap_or(0.);
                let (min, max) = limits(arg);
                let next = (n + if op == "increment" { 1. } else { -1. }).clamp(min, max);
                self.preset_set(arg, &next.to_string(), w, cx)
            }
            "help" => {
                mac::browse("https://support.typora.io/Export/");
            }
            "edit" if matches!(arg, "wrap-hard" | "wrap-preserve") => {
                let mode = if arg == "wrap-hard" {
                    "auto"
                } else {
                    "preserve"
                };
                self.preset_set(
                    "markdownWrap",
                    if p.get("markdownWrap") == mode {
                        "none"
                    } else {
                        mode
                    },
                    w,
                    cx,
                )
            }
            "edit" => {
                let Some(s) = setting(arg).or_else(|| {
                    setting("paperSize").filter(|_| matches!(arg, "paperWidth" | "paperHeight"))
                }) else {
                    return;
                };
                let label = match arg {
                    "paperWidth" => self.tr("Width (mm)", "宽度（毫米）"),
                    "paperHeight" => self.tr("Height (mm)", "高度（毫米）"),
                    _ => self.tr(s.en, s.zh),
                };
                match s.choices {
                    "bool" => self.preset_set(arg, if p.on(arg) { "false" } else { "true" }, w, cx),
                    "text" | "number" => {
                        let help=match arg{
                            "commandArgs"=>self.tr("Use ${outputPath}, ${currentPath}, ${currentFolder} or ${currentFileName}. Input comes from stdin.","可用 ${outputPath}、${currentPath}、${currentFolder}、${currentFileName}。原文从标准输入传入。"),
                            "command"=>self.tr("Enter the absolute path of a trusted program.","输入可信程序的绝对路径。"),
                            "pandocExtra"=>self.tr("Quote arguments containing spaces. Select the output path when exporting.","带空格的参数请加引号。输出路径在导出时选择。"),
                            "header"|"footer"=>self.tr("Variables include ${title}, ${author}, ${filename}, ${date}, ${pageNo} and ${pageCount}.","可用 ${title}、${author}、${filename}、${date}、${pageNo} 和 ${pageCount}。"),
                            "appendHead"|"appendBody"=>self.tr("Static HTML can include YAML variables such as ${title}. Scripts are removed.","支持静态 HTML 和 ${title} 等 YAML 变量。脚本会被移除。"),
                            _=>""
                        };
                        self.preset_prompt(
                            &format!("preset-field:{arg}"),
                            label,
                            help,
                            value(&p, arg),
                        )
                    }
                    other => {
                        let choices = if arg == "exportTheme" {
                            std::iter::once("Current Theme/当前主题".to_owned())
                                .chain(Prefs::themes())
                                .collect::<Vec<_>>()
                        } else {
                            other.split('|').map(str::to_owned).collect()
                        };
                        let items = choices
                            .iter()
                            .map(|item| {
                                let (name, label) = item
                                    .split_once('/')
                                    .map_or((item.as_str(), item.as_str()), |(en, zh)| {
                                        (en, p.tr(en, zh))
                                    });
                                let name = if arg == "exportTheme" && name == "Current Theme" {
                                    "Current"
                                } else {
                                    name
                                };
                                let label = if arg.starts_with("markdown") {
                                    export_option(&p, arg, name)
                                } else {
                                    label.to_string()
                                };
                                let mut item =
                                    Choice::new(&format!("preset:choose:{arg}:{name}"), &label, "");
                                item.checked = p.get(arg) == name;
                                item
                            })
                            .collect();
                        self.popup(items, (self.screen.w - 271., self.mouse.1));
                    }
                }
            }
            _ => (),
        }
    }
}
fn profile_top(index: usize) -> f32 {
    32. + 23. * index as f32 + if index >= 4 { 9. } else { 0. }
}

#[derive(Clone, Copy)]
enum Row {
    Title(&'static str, &'static str),
    Check(&'static str, &'static str, &'static str),
    Field(&'static str),
    Arguments,
    Space,
    Margin,
    Paper,
}
impl Row {
    fn height(&self) -> f32 {
        match self {
            Self::Title(..) => 26.,
            Self::Check(..) => 26.,
            Self::Space => 14.,
            Self::Field("appendHead" | "appendBody") => 92.,
            Self::Field(key) if key.starts_with("margin") => 32.,
            Self::Field(..) | Self::Arguments => 26.,
            Self::Margin => 32.,
            Self::Paper => 32.,
        }
    }
}
fn rows(kind: &str, p: &Prefs) -> Vec<Row> {
    use Row::*;
    let mut out = Vec::new();
    match kind {
        "" => {
            out.extend([
                Title("Default Folder for Exported File", "导出文件的默认文件夹"),
                Field("exportLocation"),
            ]);
            if p.get("exportLocation") == "Custom" {
                out.push(Field("exportDirectory"))
            }
            out.extend([Space, Title("Pandoc Path", "Pandoc 路径"), Field("pandoc")])
        }
        "pdf" => {
            out.extend([Title("Paper Size", "纸张大小"), Field("page"), Margin]);
            if p.get("marginType") == "Custom" {
                out.extend(["marginTop", "marginBottom", "marginLeft", "marginRight"].map(Field))
            } else if p.get("marginType") == "Uniform" {
                out.push(Field("margin"))
            }
            out.extend([
                Paper,
                Space,
                Title("Theme", "主题"),
                Field("exportTheme"),
                Space,
                Title("Page Break", "分页"),
                Check(
                    "pdfBreak",
                    "Page Break Between Top Headings",
                    "一级标题之间分页",
                ),
                Space,
                Title("Header", "页眉"),
                Field("header"),
                Space,
                Title("Footer", "页脚"),
                Field("footer"),
                Space,
                Check("landscape", "Landscape", "横向打印"),
                Check("pageNumber", "Show Page Numbers", "显示页码"),
                Check("pdfOutline", "Generate PDF Outline", "生成 PDF 大纲"),
                Space,
                Title("Author", "作者"),
                Field("author"),
                Space,
                Title("Subject", "主题信息"),
                Field("subject"),
                Space,
                Title("Append Extra Content", "追加内容"),
                Field("appendBody"),
            ]);
        }
        "html" | "plain" => {
            if kind == "html" {
                out.extend([
                    Title("Outline", "大纲"),
                    Check("htmlSidebar", "Include Outline Sidebar", "包含大纲侧边栏"),
                    Space,
                ])
            }
            out.extend([
                Title("Append in <head />", "在 <head /> 内追加"),
                Field("appendHead"),
                Space,
                Title("Append in <body />", "在 <body /> 内追加"),
                Field("appendBody"),
                Space,
            ]);
            if kind == "html" {
                out.extend([Title("Theme", "主题"), Field("exportTheme"), Space])
            }
            out.push(Check("htmlImage", "Embed Local Images", "内嵌本地图片"))
        }
        "image" => out.extend([
            Title("Format", "图片格式"),
            Field("imageFormat"),
            Space,
            Title("Width (px)", "宽度（像素）"),
            Field("imageWidth"),
            Space,
            Title("Font Size (px)", "字号（像素）"),
            Field("imageFont"),
            Space,
            Title("Image Quality", "图片质量"),
            Field("imageQuality"),
            Space,
            Title("Theme", "主题"),
            Field("exportTheme"),
        ]),
        "custom" => {
            out.extend([
                Title("Export Program", "导出程序"),
                Field("command"),
                Space,
                Title("Arguments", "命令参数"),
                Field("commandArgs"),
                Space,
                Title("Show Save File Dialog", "导出时选择路径"),
                Field("customDestination"),
            ]);
            if p.get("customDestination") == "File" {
                out.extend([
                    Space,
                    Title("File Extension", "文件扩展名"),
                    Field("outputExtension"),
                ]);
            }
            out.extend([
                Space,
                Check("showOutput", "Show command output", "显示命令输出"),
            ])
        }
        _ => {
            out.extend([Title("Arguments", "参数"), Arguments]);
            if kind != "markdown" {
                out.extend([
                    Space,
                    Title("Extra Arguments", "附加参数"),
                    Field("pandocExtra"),
                ])
            }
            match kind {
                "docx" | "odt" => out.extend([
                    Space,
                    Title("Style Reference", "参考样式"),
                    Field("referenceDoc"),
                ]),
                "epub" => out.extend([
                    Space,
                    Title("Stylesheet", "样式表"),
                    Field("epubCSS"),
                    Space,
                    Title("Cover Image", "封面图片"),
                    Field("cover"),
                    Space,
                    Title("Chapter Level", "章节标题级别"),
                    Field("chapterLevel"),
                ]),
                "tex" | "latexpdf" | "pandoc" | "reveal" => {
                    if kind == "latexpdf" {
                        out.extend([Space, Title("PDF Engine", "PDF 引擎"), Field("pdfEngine")])
                    }
                    if kind == "pandoc" {
                        out.extend([
                            Space,
                            Title("Target Format", "目标格式"),
                            Field("pandocTarget"),
                            Space,
                            Title("File Extension", "文件扩展名"),
                            Field("outputExtension"),
                            Space,
                            Title("Raw Type", "原始内容类型"),
                            Field("pandocRaw"),
                        ])
                    }
                    out.extend([Space, Title("Template", "模板"), Field("pandocTemplate")])
                }
                "markdown" => {
                    out.extend([
                        Space,
                        Title("Markdown Variants", "Markdown 格式"),
                        Field("markdownSpec"),
                        Space,
                        Title("Line Wrap", "自动折行"),
                        Check("wrap-hard", "Hard line wrap", "硬换行"),
                    ]);
                    if p.get("markdownWrap") == "auto" {
                        out.extend([Title("Column Width", "最大列宽"), Field("markdownColumns")])
                    }
                    out.extend([
                        Space,
                        Title("End of Line", "换行符"),
                        Field("markdownEol"),
                        Space,
                        Title("Indent", "缩进"),
                        Field("markdownIndent"),
                        Space,
                        Title("Unicode Characters", "Unicode 字符"),
                        Check(
                            "markdownAscii",
                            "Use only ASCII characters in output",
                            "输出中只使用 ASCII 字符",
                        ),
                        Space,
                        Title("Reference Links", "引用式链接"),
                        Check(
                            "markdownRefs",
                            "Use reference-style links",
                            "使用引用式链接",
                        ),
                        Space,
                        Title("Footnotes and References Location", "脚注和引用位置"),
                        Field("markdownLocation"),
                        Space,
                        Title("Math", "数学公式"),
                        Check(
                            "markdownWebTex",
                            "Convert TeX formulas to web images",
                            "将 TeX 公式转换为网络图片",
                        ),
                        Space,
                        Title("Other Options", "其他选项"),
                    ]);
                    if p.get("markdownWrap") != "auto" {
                        out.push(Check(
                            "wrap-preserve",
                            "Preserve line breaks",
                            "保留原有换行",
                        ))
                    }
                    out.extend([
                        Space,
                        Title("Extra Arguments", "附加参数"),
                        Field("pandocExtra"),
                    ]);
                }
                _ => (),
            }
            if matches!(
                kind,
                "pandoc" | "markdown" | "wiki" | "opml" | "textile" | "rst"
            ) {
                out.extend([
                    Space,
                    Check("standalone", "Standalone Document", "独立文档"),
                ])
            }
        }
    }
    if matches!(kind, "html" | "plain" | "pdf") {
        out.push(Check(
            "exportYaml",
            "Read Export Settings from YAML",
            "从 YAML 读取导出设置",
        ))
    }
    if kind == "custom" && p.get("customDestination") == "None" {
        return out;
    }
    out.extend([
        Space,
        Title("After Export", "导出后"),
        Check(
            "revealExport",
            "Open exported file location",
            "打开导出文件所在的文件夹",
        ),
    ]);
    if !matches!(kind, "" | "custom") {
        out.push(Check("openExport", "Open exported file", "打开导出文件"))
    }
    out
}
pub(super) struct Palette {
    pub(super) bg: u32,
    pub(super) fg: u32,
    pub(super) border: u32,
    pub(super) muted: u32,
    pub(super) field: u32,
    pub(super) hover: u32,
    pub(super) off: u32,
    pub(super) accent: u32,
}
impl Palette {
    pub(super) fn new(dark: bool) -> Self {
        if dark {
            Self {
                bg: 0x333335,
                fg: 0xe6e6e8,
                border: 0x626266,
                muted: 0xb3b3b7,
                field: 0x242426,
                hover: 0x47474b,
                off: 0x55555b,
                accent: 0x0a84ff,
            }
        } else {
            Self {
                bg: 0xededed,
                fg: 0x333333,
                border: 0xb1b1b1,
                muted: 0x737373,
                field: 0xffffff,
                hover: 0xdddddf,
                off: 0xc7c7c7,
                accent: 0x007aff,
            }
        }
    }
    pub(super) fn dropdown(&self, b: &mut Brush, r: Rect, label: &str) {
        b.stroke(
            r.slide(0., 0.5),
            4.,
            self.field,
            mix(self.field, self.border, 0.65),
            0.8,
        );
        b.label(
            Rect::new(r.x + 8., r.y, r.w - 27., r.h),
            label,
            11.,
            self.fg,
        );
        let button = Rect::new(r.right() - 14.5, r.y + 3., 12., 12.);
        b.round(button, 3., self.accent);
        b.icon(button, "chevron.up.chevron.down", 8.5, 0xffffff)
    }
}
impl Editor {
    pub(super) fn template_sheet(&mut self, b: &mut Brush) {
        let palette = Palette::new(self.theme.dark);
        let r = Rect::new((self.screen.w - 298.) / 2., 38., 298., 214.);
        self.overlay.box_rect = r;
        self.hits.clear();
        b.alpha(self.screen, 0, 28);
        b.shadow(r, 7., 68);
        b.round(r, 7., palette.field);
        b.center(
            Rect::new(r.x + 8., r.y + 50., 282., 28.),
            self.tr("Add From a Template", "从模板添加"),
            16.,
            palette.fg,
        );
        let pick = Rect::new(r.x + 33., r.y + 104., 232., 18.);
        if let Some(t) = profiles::templates().find(|e| e.kind == self.export_pane.template) {
            palette.dropdown(
                b,
                pick,
                if t.kind == "pdf" {
                    "PDF (WebKit)"
                } else {
                    t.title(&self.prefs)
                },
            )
        }
        self.hit(pick, "preset:templates");
        for (id, label, x, width) in [
            ("cancel", self.tr("Cancel", "取消"), 20., 72.),
            ("accept", self.tr("Add", "添加"), 206., 56.),
        ] {
            let btn = Rect::new(r.x + x, r.y + 160., width, 23.);
            let primary = id == "accept";
            b.stroke(
                btn,
                4.,
                if primary {
                    palette.accent
                } else {
                    palette.field
                },
                if primary {
                    palette.accent
                } else {
                    palette.border
                },
                0.7,
            );
            b.center(btn, label, 13., if primary { 0xffffff } else { palette.fg });
            self.hit(btn, id)
        }
    }
    pub(super) fn export_settings(&mut self, b: &mut Brush, side: f32) {
        let c = Palette::new(self.theme.dark);
        let entries = profiles::list(&self.prefs);
        let index = entries
            .iter()
            .position(|e| e.id == self.export_pane.selected);
        if index.is_none() {
            self.export_pane.selected.clear()
        }
        let h = self.screen.h;
        let label_width = index.map_or(0., |i| {
            let mut font = gpui::font(crate::paint::SYSTEM);
            font.weight = gpui::FontWeight::SEMIBOLD;
            f32::from(
                b.line(entries[i].title(&self.prefs), font, 12., c.fg)
                    .width(),
            ) + 18.
        });
        let allowed = (self.screen.w - side - 355.).clamp(142., 177.);
        let area = Rect::new(
            side + 17.,
            32.,
            label_width.ceil().clamp(142., allowed),
            h - 73.,
        );
        let end = profile_top(entries.len() - 1) + 23.;
        self.export_pane.list = Rect::new(area.x - 6., area.y, area.w + 12., area.h);
        self.export_pane.max = (end - area.h).max(0.);
        self.export_pane.scroll = self.export_pane.scroll.min(self.export_pane.max);
        let offset = area.y - self.export_pane.scroll;
        b.clip(area, |b| {
            for y in [27., 128.] {
                b.fill(
                    Rect::new(area.x + 8., offset + y, area.w - 22., 1.),
                    mix(c.bg, c.fg, 0.09),
                )
            }
            for i in 0..=entries.len() {
                let (id, label, y) = if i == 0 {
                    ("", self.tr("General", "通用"), 0.)
                } else {
                    let e = &entries[i - 1];
                    (e.id.as_str(), e.title(&self.prefs), profile_top(i - 1))
                };
                let row = Rect::new(area.x, offset + y, area.w, 23.);
                if !row.intersects(area) {
                    continue;
                }
                let selected = self.export_pane.selected == id;
                let action = format!("preset:select:{id}");
                if selected || self.hover == action {
                    b.round(row, 2., if selected { c.bg } else { c.hover })
                }
                b.label_with(
                    Rect::new(row.x + 8., row.y, row.w - 9., 23.),
                    label,
                    12.,
                    c.fg,
                    selected,
                    0,
                );
                self.hit(
                    Rect::new(
                        row.x,
                        row.y.max(area.y),
                        row.w,
                        row.bottom().min(area.bottom()) - row.y.max(area.y),
                    ),
                    &action,
                );
            }
        });
        if end > area.h
            && (area.inset(-5.).contains(self.mouse.0, self.mouse.1)
                || self.export_pane.scroll > 0.)
        {
            b.round(
                Rect::new(
                    area.right() - 5.,
                    area.y + self.export_pane.scroll * area.h / end,
                    5.,
                    area.h * area.h / end,
                ),
                2.5,
                mix(c.bg, c.fg, 0.33),
            )
        }
        let toolbar = Rect::new(area.x, h - 34., area.w, 25.);
        b.round(toolbar, 5., c.bg);
        for (op, symbol, x, active) in [
            ("add", "plus", 17., true),
            ("remove", "minus", 34., index.is_some_and(|i| i >= 4)),
            ("up", "arrow.up", 94., index.is_some_and(|i| i > 4)),
            (
                "down",
                "arrow.down",
                112.,
                index.is_some_and(|i| i >= 4 && i + 1 < entries.len()),
            ),
            ("rename", "pencil", 132., index.is_some_and(|i| i >= 4)),
        ] {
            let x = if x > 40. { x + toolbar.w - 142. } else { x };
            let rect = Rect::new(toolbar.x + x - 9., toolbar.y + 2., 18., 21.);
            let id = format!("preset:{op}");
            if active {
                self.hit(rect, &id);
                if self.hover == id {
                    b.round(rect, 3., c.hover)
                }
            }
            b.icon(rect, symbol, 14., if active { c.muted } else { c.off })
        }
        let kind = index.map_or("", |i| entries[i].kind.as_str());
        let p = self.current_export();
        let rows = rows(kind, &p);
        let mut y = if matches!(kind, "pdf" | "markdown" | "custom" | "pandoc") {
            21.
        } else {
            4.
        };
        let height = y + rows.iter().map(|r| r.height()).sum::<f32>() + 12.;
        self.settings_max = (height - (h - 42.)).max(0.);
        self.settings_scroll = self.settings_scroll.min(self.settings_max);
        let view = Rect::new(
            area.right() + 16.,
            32.,
            self.screen.w - area.right() - 36.,
            h - 32.,
        );
        y += view.y - self.settings_scroll;
        b.clip(view, |b| {
            let panel = Rect::new(view.x, view.y - self.settings_scroll, view.w, height);
            b.round(panel, 6., c.bg);
            for row in rows {
                let row_rect = Rect::new(panel.x + 16., y, panel.w - 32., row.height());
                if view.intersects(row_rect) {
                    self.export_row(b, &c, &p, row, row_rect)
                }
                y += row.height();
            }
        });
        for hit in self
            .hits
            .iter_mut()
            .filter(|e| e.id.starts_with("preset:") && e.r.x >= view.x)
        {
            if hit.r.y < view.y {
                hit.r.h = (hit.r.bottom() - view.y).max(0.);
                hit.r.y = view.y
            }
        }
        if self.settings_max > 0.
            && let Some(opacity) = self.scrollbar_opacity(self.screen.w)
        {
            let rate = view.h / (view.h + self.settings_max);
            b.round(
                Rect::new(
                    self.screen.w - 8.,
                    view.y + rate * self.settings_scroll,
                    5.,
                    rate * view.h,
                ),
                2.5,
                mix(c.bg, c.fg, 0.32 * opacity),
            )
        }
    }

    fn export_number(&mut self, b: &mut Brush, p: &Prefs, c: &Palette, key: &str, r: Rect) {
        let v = value(p, key);
        let field = Rect::new(r.x, r.y + 5., r.w, 24.);
        b.stroke(field, 0., mix(c.field, c.bg, 0.55), c.border, 1.);
        b.label(
            Rect::new(field.x + 5., field.y, field.w - 21., field.h),
            v,
            12.,
            c.fg,
        );
        self.hit(field, &format!("preset:edit:{key}"));
        let control = Rect::new(field.right() - 14., field.y + 4., 10., 16.);
        b.stroke(control, 3., c.field, c.hover, 0.7);
        for (i, op, icon) in [
            (0, "increment", "chevron.up"),
            (1, "decrement", "chevron.down"),
        ] {
            let half = Rect::new(control.x, control.y + 8. * i as f32, 10., 8.);
            b.icon(half, icon, 6., c.fg);
            self.hit(half, &format!("preset:{op}:{key}"))
        }
    }
    fn export_row(&mut self, b: &mut Brush, c: &Palette, p: &Prefs, row: Row, r: Rect) {
        let x = r.x + 16.;
        let width = r.w - 45.;
        let field = Rect::new(
            x,
            r.y + 4.,
            width
                + if matches!(row,Row::Field(key) if key.starts_with("markdown")) {
                    1.5
                } else {
                    0.
                },
            17.,
        );
        let pair = (x + 99.).min(r.right() - 128.);
        let prefix = Rect::new(x + 0.5, r.y + 0.5, pair - x - 1., r.h);
        match row {
            Row::Space => (),
            Row::Title(en, zh) => {
                let label = p.tr(en, zh);
                b.label(r.slide(0.5, -1.), label, 13., c.fg);
                if matches!(en, "Header" | "Footer") {
                    let start = if p.zh() { r.x + 34. } else { r.x + 56. };
                    let help = Rect::new(start, r.y - 1., 110., r.h);
                    b.label(
                        help,
                        p.tr("Learn More…", "了解更多…"),
                        12.,
                        if self.theme.dark { 0x90a7e8 } else { 0x565d94 },
                    );
                    self.hit(help, "preset:help")
                }
            }
            Row::Check(key, en, zh) => {
                let checkbox = Rect::new(x, r.y + 7., 12., 12.);
                let checked = match key {
                    "wrap-hard" => p.get("markdownWrap") == "auto",
                    "wrap-preserve" => p.get("markdownWrap") == "preserve",
                    _ => p.on(key),
                };
                if checked {
                    b.round(checkbox, 2., c.accent);
                    b.icon(checkbox, "checkmark", 10., 0xffffff)
                } else {
                    b.stroke(checkbox, 2., c.field, mix(c.field, c.border, 0.55), 0.8)
                }
                b.label(
                    Rect::new(x + 20.5, r.y - 0.5, r.w - 36., r.h),
                    p.tr(en, zh),
                    13.,
                    c.fg,
                );
                self.hit(r, &format!("preset:edit:{key}"))
            }
            Row::Arguments => {
                let target = Path::new("${outputPath}");
                let title = profiles::resolve(p, &self.export_pane.selected)
                    .and_then(|e| e.program(p, "pandoc", None, target).ok())
                    .map(|cmd| {
                        cmd.get_args()
                            .map(|a| a.to_string_lossy())
                            .collect::<Vec<_>>()
                            .join(" ")
                    })
                    .unwrap_or_default();
                let rect = Rect::new(x + 0.5, r.y + 1., width + 1.5, 24.);
                b.stroke(rect, 0., c.bg, c.border, 0.7);
                b.label(rect.inset(3.), &title, 11., c.muted)
            }
            Row::Margin => {
                b.label(prefix, p.tr("Margin", "页边距"), 12., c.fg);
                let rect = Rect::new(pair, r.y + 8., (r.right() - pair - 32.5).max(80.), 17.);
                c.dropdown(b, rect, &p.display(setting("marginType").unwrap()));
                self.hit(rect, "preset:edit:marginType")
            }
            Row::Paper => {
                b.label(prefix, p.tr("Width x Height", "宽 × 高"), 12., c.fg);
                let n = ((r.right() - pair - 66.) / 2.).clamp(33., 56.);
                self.export_number(b, p, c, "paperWidth", Rect::new(pair, r.y, n, r.h));
                b.label(Rect::new(pair + n + 4., r.y, 33., r.h), "mm x", 12., c.fg);
                self.export_number(
                    b,
                    p,
                    c,
                    "paperHeight",
                    Rect::new(pair + n + 37., r.y, n, r.h),
                );
                b.label(
                    Rect::new(pair + 2. * n + 41., r.y, 27., r.h),
                    "mm",
                    12.,
                    c.fg,
                );
            }
            Row::Field(key) => {
                let Some(s) = setting(key) else { return };
                if key.starts_with("margin") {
                    let label = if key == "margin" {
                        p.tr("All Sides", "所有边距")
                    } else {
                        p.tr(s.en, s.zh)
                    };
                    b.label(prefix, label, 12., c.fg);
                    self.export_number(b, p, c, key, Rect::new(pair, r.y, 56., r.h));
                    b.label(Rect::new(pair + 60., r.y, 38., r.h), "mm", 12., c.fg);
                    return;
                }
                if s.choices == "text" {
                    let rect = Rect::new(x, r.y + 1., width, r.h - 3.);
                    let title = p.get(key);
                    let hint = match key {
                        "commandArgs" => "${outputPath}",
                        "header" | "footer" => p.tr("None", "无"),
                        "pandoc" => p.tr("(Auto Detect)", "（自动检测）"),
                        _ => "",
                    };
                    b.stroke(rect, 0., mix(c.field, c.bg, 0.38), c.border, 0.8);
                    if title.is_empty() {
                        b.label(rect.inset(4.), hint, 12., mix(c.bg, c.fg, 0.4))
                    } else {
                        for (i, part) in title
                            .lines()
                            .take(if r.h > 60. { 5 } else { 1 })
                            .enumerate()
                        {
                            b.label(
                                Rect::new(x + 4., rect.y + 3. + 16. * i as f32, width - 8., 16.),
                                part,
                                12.,
                                c.fg,
                            )
                        }
                    }
                    if matches!(
                        key,
                        "pandoc"
                            | "exportDirectory"
                            | "command"
                            | "referenceDoc"
                            | "epubCSS"
                            | "cover"
                            | "pandocTemplate"
                            | "pdfEngine"
                    ) {
                        let button = Rect::new(rect.right() + 4., r.y, 23., r.h);
                        b.icon(button, "folder.fill", 15., c.muted);
                        self.hit(button, &format!("preset:browse:{key}"))
                    }
                    self.hit(rect, &format!("preset:edit:{key}"))
                } else if s.choices == "number" {
                    self.export_number(b, p, c, key, Rect::new(x, r.y - 3., width, 32.))
                } else {
                    let title = if key.starts_with("markdown") {
                        export_option(p, key, p.get(key))
                    } else if key == "exportTheme" && p.get(key) == "Current" {
                        p.tr("Current Theme", "当前主题").to_owned()
                    } else {
                        p.display(s)
                    };
                    c.dropdown(b, field, &title);
                    self.hit(field, &format!("preset:edit:{key}"));
                    if key == "exportTheme" {
                        let hint = Rect::new(field.right() + 12., r.y, 20., r.h);
                        b.icon(hint, "questionmark.circle", 15., c.muted);
                        self.hit(hint, "preset:help")
                    }
                }
            }
        }
    }
}
