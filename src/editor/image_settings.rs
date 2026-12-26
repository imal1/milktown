use super::export_settings::Palette;
use super::*;

fn image_action_label(p: &Prefs, id: &str) -> &'static str {
    match id {
        "Current" => p.tr(
            "Copy image to current folder (./)",
            "复制图片到当前目录 (./)",
        ),
        "Assets" => p.tr("Copy image to ./assets", "复制图片到 ./assets"),
        "Document" => p.tr(
            "Copy image to ./${filename}.assets",
            "复制图片到 ./${filename}.assets",
        ),
        "Copy" => p.tr("Copy image to custom folder", "复制图片到指定目录"),
        "Upload" => p.tr("Upload image", "上传图片"),
        _ => p.tr("No special action", "无特殊操作"),
    }
}
impl Editor {
    pub(super) fn image_popup(&mut self, key: &str) -> bool {
        if key != "images" {
            return false;
        }
        let entries = ["Keep", "Current", "Assets", "Document", "Copy", "Upload"]
            .into_iter()
            .map(|v| {
                let mut choice = Choice::new(
                    &format!("set:images:{v}"),
                    image_action_label(&self.prefs, v),
                    "",
                );
                choice.checked = v == self.prefs.get("images");
                choice
            })
            .collect();
        self.popup(
            entries,
            (
                (self.screen.w * 190. / 720.).clamp(176., 206.) + 41.,
                self.mouse.1,
            ),
        );
        true
    }
    pub(super) fn image_pref_action(&mut self, id: &str, w: &mut Window, cx: &mut Context<Self>) {
        match id {
            "folder" => self.spawn_job(w, "image-pref-folder", "openPanel", json!({"folder":true})),
            "reset" => {
                if let Some(default) = SETTINGS.iter().find(|s| s.key == "imageFolder") {
                    self.prefs.set(default.key, default.default);
                    self.apply_prefs(w, cx)
                }
            }
            "upic" | "guide" => {
                let url = if id == "upic" {
                    "https://github.com/gee1k/uPic/releases"
                } else {
                    "https://support.typora.io/Upload-Image/"
                };
                mac::call("open", json!({"url":url}));
            }
            _ => (),
        }
    }
    pub(super) fn image_settings(&mut self, b: &mut Brush, side: f32) {
        let w = self.screen.w;
        let h = self.screen.h;
        let left = side + 25.;
        let x = left + 16.;
        let end = w - 31.;
        let c = Palette::new(self.theme.dark);
        let p = &self.prefs;
        let tr = |en: &'static str, zh: &'static str| p.tr(en, zh);
        let blue = if self.theme.dark { 0xaeccff } else { 0x505795 };
        let images = p.get("images");
        let copies = images == "Copy";
        let service = p.get("imageService");
        let server = matches!(service, "PicGo" | "PicList");
        let command = !server && service != "iPic";
        let shift = if copies { 0. } else { -72. };
        let end_fields = if command {
            526.
        } else if server {
            495.
        } else {
            463.
        };
        self.settings_max = (end_fields + shift + 126. - h).max(0.);
        self.settings_scroll = self.settings_scroll.min(self.settings_max);
        let top = -self.settings_scroll;
        let s = top + shift;
        let mut hits = Vec::new();
        let area = Rect::new(side + 1., 0., w - side - 1., h);
        b.clip(area, |b| {
            for (title, y, key, help_x) in [
                (tr("When Insert...", "插入图片时"), top + 41., "images", if p.zh() { 83. } else { 103. }),
                (tr("Preferred Image Syntax", "图片语法偏好"), s + 254., "relative", if p.zh() { 97. } else { 165. }),
                (tr("Image Upload Setting", "图片上传设置"), s + 372., "imageService", if p.zh() { 97. } else { 151. }),
                (tr("Other Options", "其他选项"), s + end_fields + 13., "", 0.),
            ] {
                b.bold(Rect::new(left, y - 12., end - left, 24.), title, 13.35, c.fg);
                if !key.is_empty() {
                    let r = Rect::new(left + help_x, y - 11., 94., 22.);
                    b.label(r, tr("Learn More...", "了解更多…"), 11.8, blue);
                    hits.push(Hit { r, id: format!("help:{key}") });
                }
            }
            let r = Rect::new(x, top + 58., w - 40.5 - x, 18.);
            c.dropdown(b, r, image_action_label(p, images));
            hits.push(Hit { r, id: "pref:images".into() });
            let field = |b: &mut Brush, key: &str, r: Rect, placeholder: &str| {
                b.stroke(r, 0., c.field, c.border, 0.9);
                let v = p.get(key);
                let caption = if v.is_empty() { placeholder } else { v };
                b.label(Rect::new(r.x + 6., r.y, r.w - 12., r.h), caption, 13., if v.is_empty() { c.muted } else { c.fg });
                Hit { r, id: format!("pref:{key}") }
            };
            if copies {
                let r = Rect::new(x, top + 83., end - x - 79.5, 24.);
                hits.push(field(b, "imageFolder", r, "./${filename}.assets"));
                for (dx, icon, id) in [(4., "folder.fill", "folder"), (24., "xmark.circle.fill", "reset")] {
                    let button = Rect::new(r.right() + dx, r.y, 20., 24.);
                    let id = format!("image-pref:{id}");
                    b.icon(button, icon, if icon == "folder.fill" { 17. } else { 13. }, if self.hover == id { c.accent } else { c.fg });
                    hits.push(Hit { r: button, id });
                }
                for (dy, text) in [
                    (
                        120.,
                        tr(
                            "Please specify a relative path to current folder which begins with './' or '../', or an",
                            "填写以 ./ 或 ../ 开头的相对路径，或指定绝对路径。",
                        ),
                    ),
                    (
                        136.,
                        tr("absolute folder path. ( '${filename}' representing current file's filename.)", "使用 ${filename} 表示当前文稿的文件名，不含扩展名。"),
                    ),
                ] {
                    b.label(Rect::new(x, top + dy - 8., end - x, 16.), text, 12., mix(c.fg, c.muted, 0.6));
                }
            }
            for (key, y, title) in [
                ("applyLocal", s + 163., tr("Apply above rules to local images", "对本地图片应用以上规则")),
                ("applyRemote", s + 189., tr("Apply above rules to online images", "对网络图片应用以上规则")),
                ("yamlUpload", s + 215., tr("Allow upload images automatically based on YAML settings", "允许根据 YAML 设置自动上传图片")),
                ("relative", s + 281., tr("Use relative path if possible", "优先使用相对路径")),
                ("dotSlash", s + 307., tr("Add ./ for relative path", "为相对路径添加 ./ 前缀")),
                ("encodeImage", s + 332., tr("Auto escape image URL when insert", "插入时自动转义图片 URL")),
                ("yamlCopy", s + end_fields + 41., tr("Allow automatic copies into document subfolders", "允许按 YAML 设置自动复制到文稿子目录")),
                ("online", s + end_fields + 67., tr("Load remote images", "加载网络图片")),
            ] {
                if y < -13. || y > h + 13. {
                    continue;
                }
                let r = Rect::new(x, y - 13., end - x - 10., 26.);
                c.checkbox(b, r, p.on(key), false);
                b.label(Rect::new(x + 20., r.y, r.w - 20., r.h), title, 13., c.fg);
                hits.push(Hit { r, id: format!("pref:{key}") });
                if matches!(key, "dotSlash" | "encodeImage" | "online") {
                    let help = Rect::new(w - 36., y - 12., 24., 24.);
                    b.icon(help, "questionmark.circle", 15., c.muted);
                    hits.push(Hit { r: help, id: format!("help:{key}") });
                }
            }
            let mid = x + 175.;
            b.label(Rect::new(x, s + 391., 169., 24.), tr("Image Uploader", "上传服务"), 12., c.fg);
            let service_box = Rect::new(mid, s + 394., end - mid, 18.);
            c.dropdown(b, service_box, if service == "Custom" { tr("Custom Command", "自定义命令") } else { service });
            hits.push(Hit {
                r: service_box,
                id: "pref:imageService".into(),
            });
            let mut button = |b: &mut Brush, r: Rect, id: &str, title: &str| {
                b.stroke(r, 4., if self.hover == id { c.hover } else { c.field }, c.border, 0.9);
                b.center(r, title, 12., c.fg);
                hits.push(Hit { r, id: id.into() });
            };
            button(b, Rect::new(x, s + 423., 97., 24.), "test_uploader", tr("Test Uploader", "验证上传选项"));
            let mut guide = mid;
            if service == "uPic" {
                button(b, Rect::new(mid, s + 423., 101., 24.), "image-pref:upic", tr("Download uPic", "下载 uPic"));
                guide += 108.;
            }
            button(b, Rect::new(x, s + end_fields + 85., 150., 22.), "open_images", tr("Open Image Folder", "打开图像目录"));
            let instructions = Rect::new(guide, s + 423., 120., 24.);
            b.label(instructions, tr("Instructions", "使用说明"), 12., blue);
            hits.push(Hit {
                r: instructions,
                id: "image-pref:guide".into(),
            });
            if command || server {
                let key = if server { "imagePort" } else { "uploader" };
                let caption = if server { tr("Local Server Port", "本地服务端口") } else { tr("Command", "上传命令") };
                b.label(Rect::new(x, s + 460., 170., 24.), caption, 12., c.fg);
                hits.push(field(b, key, Rect::new(mid, s + 460., end - mid, 24.), tr("Program path", "可执行文件路径")));
                if command {
                    b.label(Rect::new(x, s + 492., 170., 24.), tr("Arguments", "上传参数"), 12., c.fg);
                    hits.push(field(b, "uploaderArgs", Rect::new(mid, s + 492., end - mid, 24.), tr("Optional", "可选")));
                }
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
