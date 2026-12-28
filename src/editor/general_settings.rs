use super::export_settings::Palette;
use super::*;

fn launch_label(p: &Prefs, value: &str) -> &'static str {
    match value {
        "Recent" => p.tr("Open last file", "打开上次的文件"),
        "Folder" => p.tr("Restore last closed folders", "恢复上次关闭的文件夹"),
        "Custom" => p.tr("Open custom folder", "打开指定文件夹"),
        "Restore" => p.tr(
            "Restore last closed files and folders",
            "恢复上次关闭的文件与文件夹",
        ),
        _ => p.tr("Open an empty document", "打开空白文稿"),
    }
}

impl Editor {
    pub(super) fn general_popup(&mut self, key: &str) -> bool {
        if key != "launch" {
            return false;
        }
        let options = ["Blank", "Recent", "Folder", "Restore", "Custom"]
            .into_iter()
            .map(|value| {
                let mut entry = Choice::new(
                    &format!("set:launch:{value}"),
                    launch_label(&self.prefs, value),
                    "",
                );
                entry.checked = self.prefs.get("launch") == value;
                entry
            })
            .collect();
        self.popup(options, (self.screen.w - 389., self.mouse.1));
        true
    }
    pub(super) fn general_action(&mut self, op: &str, w: &mut Window, cx: &mut Context<Self>) {
        match op {
            "folder" => self.spawn_job(
                w,
                "launch-folder",
                "openPanel",
                json!({"folder":true,"dir":self.prefs.get("launchFolder")}),
            ),
            "shortcuts" => {
                mac::call("keyboard-shortcuts", json!({}));
            }
            "gallery" => {
                mac::call("open", json!({"url":"https://themes.typora.io/"}));
            }
            "theme-help" => {
                mac::call(
                    "open",
                    json!({"url":"https://support.typora.io/About-Themes/"}),
                );
            }
            "speeds" => {
                let p = &self.prefs;
                let entries = [
                    ("300", p.tr("Reset to Default", "恢复默认值")),
                    ("120", p.tr("120  words/minute (Slow)", "120 字/分钟（慢）")),
                    (
                        "240",
                        p.tr("240  words/minute (Medium)", "240 字/分钟（中等）"),
                    ),
                    ("382", p.tr("382  words/minute (Fast)", "382 字/分钟（快）")),
                ]
                .into_iter()
                .map(|(n, label)| {
                    let mut c = Choice::new(&format!("set:speed:{n}"), label, "");
                    c.checked = p.get("speed") == n;
                    c
                })
                .collect();
                self.popup(entries, (self.screen.w - 241., self.mouse.1))
            }
            "custom-size" => {
                if self.prefs.number("fontSize") == 0 {
                    let size = self.theme.size.round().clamp(9., 60.) as usize;
                    self.prefs.set("fontSize", size);
                    self.apply_prefs(w, cx)
                }
            }
            "auto-size" => {
                self.prefs.set("fontSize", 0);
                self.apply_prefs(w, cx)
            }
            _ => {
                if let Some((command, key)) = op.split_once(':') {
                    let (min, max) = match key {
                        "speed" => (1, 9999),
                        "fontSize" => (9, 60),
                        _ => return,
                    };
                    let current = self.prefs.number(key);
                    let n = match command {
                        "inc" => current.saturating_add(1),
                        "dec" => current.saturating_sub(1),
                        _ => return,
                    };
                    self.prefs.set(key, n.clamp(min, max));
                    self.apply_prefs(w, cx);
                }
            }
        }
    }
    pub(super) fn general_settings(&mut self, b: &mut Brush, side: f32) {
        let p = &self.prefs;
        let w = self.screen.w;
        let h = self.screen.h;
        let custom = p.get("launch") == "Custom";
        let height = if self.category == 6 {
            if custom { 695. } else { 662. }
        } else {
            756.
        };
        self.settings_max = (height - h).max(0.);
        self.settings_scroll = self.settings_scroll.min(self.settings_max);
        let area = Rect::new(side + 1., 0., w - side - 1., h);
        let mut pane = Pane {
            p,
            hits: Vec::new(),
            hover: &self.hover,
            top: -self.settings_scroll,
            x: side + 41.,
            w,
            c: Palette::new(self.theme.dark),
            blue: if self.theme.dark { 0xaeccff } else { 0x505795 },
        };
        b.clip(area, |b| {
            if self.category == 6 {
                pane.general(b, custom)
            } else {
                pane.appearance(b)
            }
        });
        self.hits.extend(
            pane.hits
                .into_iter()
                .filter(|hit| hit.r.bottom() > 0. && hit.r.y < h),
        );
    }
}

struct Pane<'a> {
    p: &'a Prefs,
    hits: Vec<Hit>,
    hover: &'a str,
    top: f32,
    x: f32,
    w: f32,
    c: Palette,
    blue: u32,
}
impl Pane<'_> {
    fn hit(&mut self, r: Rect, id: &str) {
        self.hits.push(Hit {
            r,
            id: id.to_owned(),
        })
    }
    fn heading(&self, b: &mut Brush, y: f32, label: &str) {
        b.bold(
            Rect::new(self.x - 16., self.top + y - 12., self.w - self.x, 24.),
            label,
            13.35,
            self.c.fg,
        )
    }
    fn help(&mut self, b: &mut Brush, y: f32, key: &str) {
        let r = Rect::new(self.w - 36., self.top + y - 12., 24., 24.);
        b.icon(r, "questionmark.circle", 15., self.c.muted);
        self.hit(r, &format!("help:{key}"))
    }
    fn check(&mut self, b: &mut Brush, y: f32, label: &str, key: &str) {
        let r = Rect::new(self.x, self.top + y - 13., self.w - 42. - self.x, 26.);
        self.c.checkbox(b, r, self.p.on(key), false);
        b.label(
            Rect::new(self.x + 20., r.y, r.w - 20., r.h),
            label,
            13.,
            self.c.fg,
        );
        self.hit(r, &format!("pref:{key}"))
    }
    fn dropdown(&mut self, b: &mut Brush, y: f32, label: &str, value: &str, key: &str) {
        let x = if label.is_empty() {
            self.x
        } else {
            self.x + 149.
        };
        let r = Rect::new(x, self.top + y - 9., (self.w - x - 70.).min(377.5), 18.);
        if !label.is_empty() {
            b.label(Rect::new(self.x, r.y, 145., r.h), label, 12., self.c.fg);
        }
        self.c.dropdown(b, r, value);
        self.hit(
            Rect::new(self.x, r.y - 3., r.right() - self.x, 24.),
            &format!("pref:{key}"),
        );
    }
    fn button(&mut self, b: &mut Brush, x: f32, y: f32, width: f32, label: &str, id: &str) {
        let r = Rect::new(self.x + x, self.top + y - 12., width, 24.);
        b.stroke(
            r,
            4.,
            if self.hover == id {
                self.c.hover
            } else {
                self.c.field
            },
            self.c.border,
            0.9,
        );
        if id == "general:speeds" {
            b.center(Rect::new(r.x, r.y, r.w - 17., 24.), label, 12., self.c.fg);
            b.fill(Rect::new(r.right() - 17., r.y, 1., r.h), self.c.border);
            b.icon(
                Rect::new(r.right() - 16., r.y, 16., 24.),
                "arrowtriangle.down.fill",
                8.,
                self.c.muted,
            );
        } else {
            b.center(r, label, 12., self.c.fg)
        }
        self.hit(r, id);
    }
    fn number(&mut self, b: &mut Brush, x: f32, y: f32, key: &str) {
        let r = Rect::new(self.x + x, self.top + y - 12., 60., 24.);
        b.stroke(r, 0., self.c.field, self.c.border, 0.95);
        b.label(
            Rect::new(r.x + 9., r.y, 35., 24.),
            self.p.get(key),
            13.,
            self.c.fg,
        );
        self.hit(r, &format!("pref:{key}"));
        let step = Rect::new(r.right() - 16., r.y + 3., 12., 18.);
        b.stroke(step, 3., self.c.field, self.c.hover, 0.8);
        for (i, id, icon) in [(0, "inc", "chevron.up"), (1, "dec", "chevron.down")] {
            let r = Rect::new(step.x, step.y + i as f32 * 9., 12., 9.);
            b.icon(r, icon, 6.5, self.c.fg);
            self.hit(r, &format!("general:{id}:{key}"));
        }
    }

    fn general(&mut self, b: &mut Brush, custom: bool) {
        let p = self.p;
        let tr = |en: &'static str, zh: &'static str| p.tr(en, zh);
        self.heading(b, 41., tr("On Launch", "启动时"));
        self.dropdown(b, 67., "", launch_label(p, p.get("launch")), "launch");
        self.help(b, 68., "launch");
        if custom {
            self.button(
                b,
                0.,
                99.,
                151.,
                tr("Select Custom Folder", "选择指定的文件夹"),
                "general:folder",
            );
            let dir = p.get("launchFolder");
            let field = Rect::new(self.x + 161., self.top + 88., self.w - self.x - 196., 22.);
            b.label(
                field,
                if dir.is_empty() {
                    tr("Choose a folder", "请选择文件夹")
                } else {
                    dir
                },
                12.,
                self.c.muted,
            );
            self.hit(field, "pref:launchFolder");
            self.top += 33.;
        }
        self.heading(b, 107., tr("Quit", "退出"));
        self.check(
            b,
            133.,
            tr(
                "Quit Milktown when last window is closed",
                "关闭最后一个窗口时退出 Milktown",
            ),
            "quitLast",
        );
        self.heading(b, 173., tr("Save & Recover", "保存与恢复"));
        self.check(
            b,
            199.,
            tr(
                "Save without asking when switch files on side panel",
                "从侧边栏切换文稿时自动保存更改",
            ),
            "saveOnSwitch",
        );
        self.heading(b, 239., tr("Language", "语言"));
        let hint = self.x + if p.zh() { 23. } else { 60. };
        b.label(
            Rect::new(hint, self.top + 228., 256., 24.),
            tr("(applied immediately)", "（立即生效）"),
            12.,
            self.blue,
        );
        self.dropdown(
            b,
            265.,
            "",
            match p.get("locale") {
                "English" => "English",
                "简体中文" => "简体中文",
                _ => tr("System Language", "跟随系统"),
            },
            "locale",
        );
        self.heading(b, 305., tr("Application Data", "应用数据"));
        self.button(
            b,
            0.,
            332.,
            139.,
            tr("Open Data Folder", "打开应用数据目录"),
            "open_support",
        );
        self.button(
            b,
            151.,
            332.,
            137.,
            tr("Reset Preferences", "恢复默认设置"),
            "reset",
        );
        self.check(b, 357., tr("Keep window always on top", "窗口置顶"), "top");
        self.check(
            b,
            383.,
            tr(
                "Show Inspect Element in the context menu",
                "在右键菜单中显示检查元素",
            ),
            "inspectMenu",
        );
        self.heading(b, 423., tr("Shortcut Keys", "快捷键"));
        self.button(
            b,
            0.,
            450.,
            143.,
            tr("Custom Shortcut Keys", "自定义快捷键"),
            "general:shortcuts",
        );
        self.heading(b, 490., tr("Zoom", "缩放"));
        self.dropdown(
            b,
            517.,
            tr("Default zoom", "默认缩放"),
            &format!("{}%", p.get("zoom")),
            "zoom",
        );
        self.heading(b, 557., tr("Update", "更新"));
        b.label(
            Rect::new(
                self.x + if p.zh() { 23. } else { 44. },
                self.top + 546.,
                160.,
                24.,
            ),
            &format!("v{}", crate::update::CURRENT_VERSION),
            12.,
            self.c.muted,
        );
        self.check(
            b,
            584.,
            tr("Check for updates automatically", "自动检查更新"),
            "autoUpdate",
        );
        self.button(
            b,
            0.,
            619.,
            139.,
            tr("Check for Updates", "检查更新"),
            "check-update",
        );
    }
    fn appearance(&mut self, b: &mut Brush) {
        let p = self.p;
        let tr = |en: &'static str, zh: &'static str| p.tr(en, zh);
        self.heading(b, 41., tr("Font Size", "字体大小"));
        let custom = p.number("fontSize") != 0;
        for (x, on, id, label) in [
            (
                0.,
                !custom,
                "general:auto-size",
                tr("Auto ( Recommended )", "自动（推荐）"),
            ),
            (
                181.,
                custom,
                "general:custom-size",
                tr("Customized", "自定义"),
            ),
        ] {
            let r = Rect::new(self.x + x, self.top + 61., 12., 12.);
            if on {
                b.round(r, 6., self.c.accent);
                b.round(r.inset(4.), 2., 0xffffff);
            } else {
                b.stroke(
                    r,
                    6.,
                    self.c.field,
                    mix(self.c.field, self.c.border, 0.7),
                    0.85,
                );
            }
            b.label(
                Rect::new(r.x + 20., self.top + 55., 152., 24.),
                label,
                13.,
                self.c.fg,
            );
            self.hit(
                Rect::new(r.x, self.top + 55., if x == 0. { 172. } else { 103. }, 24.),
                id,
            );
        }
        if custom {
            self.number(b, 300., 67., "fontSize")
        }
        self.heading(b, 107., tr("Word Count", "字数统计"));
        self.check(
            b,
            134.,
            tr("Always Show Word Count", "始终显示字数统计"),
            "wordCount",
        );
        b.label(
            Rect::new(self.x, self.top + 148., 101., 24.),
            tr("Reading Speed:", "阅读速度"),
            13.,
            self.c.fg,
        );
        self.number(b, 103., 160., "speed");
        b.label(
            Rect::new(self.x + 171., self.top + 148., 80., 24.),
            tr("words / min", "字 / 分钟"),
            13.,
            self.c.fg,
        );
        self.button(
            b,
            254.5,
            161.5,
            122.,
            tr("Reset to Default", "恢复默认值"),
            "general:speeds",
        );
        self.heading(b, 199., tr("Left Panel", "侧边栏"));
        self.check(
            b,
            226.,
            tr("Collapsible Outline on Left Panel", "允许折叠侧边栏大纲"),
            "collapsible",
        );
        self.heading(b, 265., tr("Themes", "主题"));
        let help = Rect::new(
            self.x + if p.zh() { 24. } else { 47. },
            self.top + 253.,
            103.,
            24.,
        );
        b.label(help, tr("Learn More...", "了解更多…"), 12., self.blue);
        self.hit(help, "general:theme-help");
        self.dropdown(
            b,
            293.5,
            tr("Light Theme", "浅色主题"),
            p.get("theme"),
            "theme",
        );
        self.dropdown(
            b,
            320.5,
            tr("Dark Theme", "深色主题"),
            p.get("darkTheme"),
            "darkTheme",
        );
        self.check(
            b,
            346.,
            tr(
                "Use separate theme in dark mode",
                "在深色模式下使用不同的主题",
            ),
            "follow",
        );
        self.help(b, 345., "follow");
        self.button(
            b,
            0.,
            377.5,
            130.,
            tr("Open Theme Folder", "打开主题文件夹"),
            "themes",
        );
        self.button(
            b,
            189.,
            377.5,
            87.,
            tr("Get Themes", "获取主题"),
            "general:gallery",
        );
        self.heading(b, 431., tr("Editor", "编辑区"));
        self.check(
            b,
            457.,
            tr("Show floating toolbar", "显示浮动工具栏"),
            "toolbar",
        );
        self.check(b, 483., tr("Show status bar", "显示状态栏"), "statusbar");
        self.check(
            b,
            509.,
            tr("Show Outline Panel by Default", "默认显示大纲面板"),
            "sidebar",
        );
        self.check(
            b,
            535.,
            tr("Highlight current heading", "高亮当前标题"),
            "currentHeading",
        );
        self.dropdown(
            b,
            562.,
            tr("Outline depth", "大纲标题级别"),
            p.get("outlineLevel"),
            "outlineLevel",
        );
        self.dropdown(
            b,
            589.,
            tr("Word count unit", "字数统计单位"),
            if p.zh() {
                match p.get("unit") {
                    "Characters" => "字符",
                    "Lines" => "行",
                    "Minutes" => "分钟",
                    _ => "词",
                }
            } else {
                p.get("unit")
            },
            "unit",
        );
        self.heading(b, 629., tr("Typography", "排版"));
        for (key, y, label) in [
            ("font", 656., tr("Body font", "正文字体")),
            ("width", 686., tr("Writing width", "写作区宽度")),
        ] {
            b.label(
                Rect::new(self.x, self.top + y - 12., 141., 24.),
                label,
                12.,
                self.c.fg,
            );
            let r = Rect::new(
                self.x + 149.,
                self.top + y - 12.,
                self.w - self.x - 217.,
                24.,
            );
            b.stroke(r, 0., self.c.field, self.c.border, 0.9);
            let value = p.get(key);
            let follow = value.is_empty() || value == "0";
            b.label(
                Rect::new(r.x + 8., r.y, r.w - 15., 24.),
                if follow {
                    tr("Use theme default", "使用主题默认值")
                } else {
                    value
                },
                12.,
                if follow { self.c.off } else { self.c.fg },
            );
            self.hit(r, &format!("pref:{key}"));
        }
        self.check(
            b,
            720.,
            tr("Allow magnification", "启用缩放手势"),
            "magnify",
        )
    }
}
