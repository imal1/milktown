use super::*;
impl Editor {
    pub(super) fn popup(&mut self, items: Vec<Choice>, pos: (f32, f32)) {
        if items.is_empty() {
            return;
        }
        let hot = items
            .iter()
            .position(|i| i.checked && i.enabled)
            .or_else(|| items.iter().position(|i| i.id != "-" && i.enabled))
            .unwrap_or(0);
        self.overlay.popup = Some(Popup {
            parent: None,
            open_after: None,
            locations: false,
            context: false,
            keyboard: false,
            items,
            pos,
            rect: Rect::default(),
            hot,
            scroll: 0.,
        });
    }
    pub(super) fn popup_ui(&mut self, b: &mut Brush) {
        if self.overlay.popup.as_ref().is_some_and(|p| p.locations) {
            self.location_panel(b);
            return;
        }
        if let Some(mut pop) = self.overlay.popup.take() {
            self.draw_popup(&mut pop, b, false);
            self.overlay.popup = Some(pop)
        }
    }
    fn draw_popup(&mut self, pop: &mut Popup, b: &mut Brush, ancestor: bool) {
        if let Some(parent) = pop.parent.as_mut() {
            self.draw_popup(parent, b, true)
        }
        let t = &self.theme;
        let h = pop.height();
        let context = pop.context;
        let icons = pop.items.iter().any(|i| !i.icon.is_empty());
        let leading = if context {
            if icons { 41. } else { 24. }
        } else {
            34.
        };
        let side = if context { 5. } else { 3. };
        let width = (pop
            .items
            .iter()
            .map(|c| {
                if context {
                    let label = b.line(&c.label, gpui::font(crate::paint::SYSTEM), 13., t.fg);
                    return (leading
                        + f32::from(label.width())
                        + c.key.chars().count() as f32 * 11.
                        + 25.)
                        .ceil();
                }
                c.label
                    .chars()
                    .map(|x| if x.is_ascii() { 7. } else { 13. })
                    .sum::<f32>()
                    + c.key.chars().count() as f32 * 11.
                    + 64.
            })
            .fold(if context { 192. } else { 182. }, f32::max))
        .min(self.screen.w - 18.);
        let height = h.min(self.screen.h - 20.).min(505.);
        let left = if let Some(parent) = pop.parent.as_ref() {
            if parent.rect.right() + width > self.screen.w - 4.
                && parent.rect.x > self.screen.w - parent.rect.right()
            {
                parent.rect.x - width + side
            } else {
                parent.rect.right() - side
            }
        } else {
            pop.pos.0
        };
        let x = left.min(self.screen.w - width - 6.).max(6.);
        let y = if let Some(parent) = pop.parent.as_ref() {
            let top = parent.rect.y + parent.item_offset(parent.hot) - parent.scroll;
            top.min(self.screen.h - height - 6.).max(6.)
        } else if pop.pos.1 + height > self.screen.h - 8. && pop.pos.1 > height + 14. {
            pop.pos.1 - height - 7.
        } else {
            (pop.pos.1).min(self.screen.h - height - 6.).max(6.)
        };
        let r = Rect::new(x, y, width, height);
        pop.rect = r;
        pop.scroll = pop.scroll.clamp(0., (h - height).max(0.));
        self.hits.push(Hit {
            r,
            id: "noop".into(),
        });
        let radius = if context { 12. } else { 9. };
        let fill = if context && !t.dark {
            0xf8f8f8
        } else {
            t.panel
        };
        let fg = if context && !t.dark { 0x262626 } else { t.fg };
        b.shadow(r, radius, if context { 48 } else { 58 });
        b.stroke(r, radius, fill, mix(fill, fg, 0.21), 0.7);
        let mut yy = y + 5. - pop.scroll;
        b.clip(r.inset(4.), |b| {
            for (i, c) in pop.items.iter().enumerate() {
                let height = pop.row_height(c);
                if c.id == "-" {
                    let inset = if context { 16. } else { 10. };
                    b.fill(
                        Rect::new(x + inset, yy + 5., width - inset * 2., 1.),
                        if context { mix(fill, fg, 0.12) } else { t.rule },
                    );
                    yy += height;
                    continue;
                }
                let row = Rect::new(x + 5., yy, width - 10., height);
                yy += height;
                if !row.intersects(r) {
                    continue;
                }
                // Checked describes the document. Highlight only the pointing
                // row, the keyboard selection, and the path to an open child.
                let selected = c.enabled
                    && i == pop.hot
                    && (ancestor
                        || pop.keyboard
                        || (row.contains(self.mouse.0, self.mouse.1)
                            && (self.hover == c.id || c.id.starts_with("location:"))));
                let path = context && ancestor;
                let col = if selected && !path {
                    0xffffff
                } else if c.enabled {
                    fg
                } else {
                    mix(fg, fill, if context { 0.70 } else { 0.52 })
                };
                if selected {
                    let focus = if path {
                        mix(fill, fg, 0.12)
                    } else if context && !t.dark {
                        0x56a2ff
                    } else {
                        t.focus
                    };
                    b.round(row, if context { 7. } else { 5. }, focus)
                }
                if c.checked || !c.icon.is_empty() {
                    let center = if context {
                        if icons { 25. } else { 15. }
                    } else {
                        19.
                    };
                    b.icon(
                        Rect::new(x + center - 11., row.y, 22., row.h),
                        if c.checked { "checkmark" } else { &c.icon },
                        13.,
                        col,
                    )
                }
                let location = c.id.strip_prefix("location:");
                let kw = if location.is_some() {
                    45.
                } else {
                    c.key.chars().count() as f32 * 11.
                };
                b.label(
                    Rect::new(x + leading, row.y, width - leading - 11. - kw, row.h),
                    &c.label,
                    13.,
                    col,
                );
                if context && c.key == "›" {
                    b.icon(
                        Rect::new(x + width - 31., row.y - 0.5, 20., row.h),
                        "chevron.right",
                        11.,
                        col,
                    );
                } else if !c.key.is_empty() {
                    let mut label = c.key.clone();
                    if context
                        && let Some((index, _)) = label.char_indices().next_back()
                        && index > 0
                    {
                        label.insert(index, ' ');
                    }
                    let mut face = gpui::font(crate::paint::SYSTEM);
                    if context {
                        face.features = gpui::FontFeatures::new([(
                            gpui::FontFeatureTag::expect_valid(*b"tnum"),
                            1,
                        )]);
                    }
                    b.label_face(
                        if context {
                            // Measure the system modifier glyphs with tabular digits.
                            let width_key =
                                f32::from(b.line(&label, face.clone(), 13., col).width()).ceil()
                                    + 1.;
                            Rect::new(x + width - width_key - 17., row.y, width_key, row.h)
                        } else {
                            Rect::new(x + width - kw - 16., row.y, kw + 3., row.h)
                        },
                        &label,
                        if context { 13. } else { 12. },
                        if selected {
                            col
                        } else if context {
                            mix(fg, fill, 0.69)
                        } else {
                            t.muted
                        },
                        face,
                        2,
                    )
                }
                if c.enabled {
                    let top = row.y.max(r.y + 4.);
                    let bottom = row.bottom().min(r.bottom() - 4.);
                    self.hits.push(Hit {
                        r: Rect::new(row.x, top, row.w, (bottom - top).max(0.)),
                        id: c.id.clone(),
                    });
                    if let Some(folder) = location
                        && selected
                    {
                        let (pin, symbol) = if c.icon == "pin.fill" {
                            ("unpin", "pin.slash")
                        } else {
                            ("pin", "pin")
                        };
                        for (index, (command, icon)) in
                            [(pin, symbol), ("forget-location", "xmark.circle")]
                                .iter()
                                .enumerate()
                        {
                            let r =
                                Rect::new(row.right() - 49. + 23. * index as f32, row.y, 23., 26.);
                            let id = format!("{command}:{folder}");
                            if self.hover == id {
                                b.round(r.inset(1.5), 4., mix(t.focus, col, 0.15))
                            }
                            b.icon(r, icon, 13., col);
                            self.hits.push(Hit { r, id });
                        }
                    }
                }
            }
        });
    }
    pub(super) fn prompt(
        &mut self,
        id: &str,
        title: &str,
        body: &str,
        fields: &[(&str, &str)],
        accept: &str,
        secondary: &str,
    ) {
        self.overlay.popup = None;
        self.overlay.quick = false;
        self.overlay.stats = false;
        self.overlay.dialog = Some(Dialog {
            diagram_options: None,
            history: None,
            retry: None,
            id: id.into(),
            title: title.into(),
            body: body.into(),
            labels: fields.iter().map(|(l, _)| l.to_string()).collect(),
            accept: accept.into(),
            secondary: secondary.into(),
        });
        self.field = None;
        for (i, (_, value)) in fields.iter().take(2).enumerate() {
            self.set_field(FIRST + i, value)
        }
        if !fields.is_empty() {
            self.select_field(FIRST)
        }
    }
    pub(super) fn dialog_ui(&mut self, b: &mut Brush) {
        let d = self.overlay.dialog.as_ref().unwrap();
        if d.diagram_options.is_some() {
            self.diagram_sheet(b);
            return;
        }
        if d.id == "preset-template" {
            self.template_sheet(b);
            return;
        }
        if d.history.is_some() {
            self.versions_ui(b);
            return;
        }
        if matches!(d.id.as_str(), "table" | "resize-table") {
            self.table_picker(b);
            return;
        }
        let w = 452f32.min(self.screen.w - 32.);
        let mut lines = vec![];
        for line in d.body.lines().take(4) {
            let mut s = String::new();
            let mut width = 0.;
            for c in line.chars() {
                width += if c.is_ascii() { 7. } else { 13. };
                if width > w - 51. {
                    lines.push(s);
                    s = String::new();
                    width = 13.
                }
                s.push(c);
            }
            lines.push(s)
        }
        lines.truncate(4);
        let height = 115. + d.labels.len() as f32 * 44. + lines.len() as f32 * 19.;
        let r = Rect::new(
            (self.screen.w - w) / 2.,
            ((self.screen.h - height) * 0.31).clamp(8., 102.),
            w,
            height,
        );
        let t = &self.theme;
        let info = d.id == "info";
        let labels = d.labels.clone();
        let accept = d.accept.clone();
        let secondary = d.secondary.clone();
        let left = r.x + 23.;
        self.overlay.box_rect = r;
        self.hits.clear();
        b.alpha(self.screen, 0, 32);
        b.shadow(r, 13., 65);
        b.stroke(r, 13., t.panel, mix(t.panel, t.fg, 0.22), 0.8);
        b.bold(
            Rect::new(left, r.y + 15., w - 44., 27.),
            &d.title,
            15.,
            t.fg,
        );
        let mut y = r.y + 44.;
        for line in lines {
            b.label(Rect::new(left, y, w - 46., 19.), &line, 13., t.fg);
            y += 19.
        }
        let color = t.muted;
        for (i, label) in labels.iter().enumerate() {
            let offset = if label.is_empty() { 0. } else { 90. };
            b.label(Rect::new(left, y + 6., offset, 32.), label, 13., color);
            self.draw_field(
                b,
                FIRST + i,
                Rect::new(left + offset, y + 6., w - 46. - offset, 32.),
                "",
            );
            y += 44.
        }
        y = r.bottom() - 46.;
        self.text_button(
            b,
            Rect::new(r.right() - 119., y, 97., 28.),
            "accept",
            &accept,
            true,
        );
        if !info {
            self.text_button(
                b,
                Rect::new(r.right() - 213., y, 84., 28.),
                "cancel",
                self.tr("Cancel", "取消"),
                false,
            )
        }
        if !secondary.is_empty() {
            self.text_button(
                b,
                Rect::new(left, y, 130f32.min(w - 249.), 28.),
                "secondary",
                &secondary,
                false,
            )
        }
    }
    pub(super) fn quick_ui(&mut self, b: &mut Brush) {
        self.hits.clear();
        self.hit(self.screen, "escape");
        let count = self.overlay.candidates.len();
        let n = (((self.screen.h - 119.) / 40.).floor().max(1.) as usize)
            .min(10)
            .min(count.max(1));
        let start = (self.overlay.quick_index + 1).saturating_sub(n);
        let boundary = self.overlay.quick_recent;
        let split = (start + 1..start + n).contains(&boundary);
        let width = (self.screen.w - 36.).min(420.);
        let r = Rect::new(
            ((self.screen.w - width) / 2. + 10.).min(self.screen.w - width - 8.),
            26.,
            width,
            55. + n as f32 * 40. + if split { 21. } else { 0. },
        );
        self.overlay.box_rect = r;
        let bg = if self.theme.dark {
            self.theme.panel
        } else {
            0xf9f9fa
        };
        let edge = mix(bg, self.theme.fg, 0.1);
        b.shadow(r, 0., 78);
        b.stroke(r, 0., bg, edge, 1.);
        self.hit(r, "noop");
        self.draw_field(
            b,
            QUICK,
            Rect::new(r.x + 5., r.y + 4., width - 10., 27.),
            self.tr("Search files by name…", "按名称搜索文件…"),
        );
        let t = &self.theme;
        if count == 0 {
            let message = if self.quick_cancel.is_some() {
                self.tr("Searching…", "正在查找…")
            } else {
                self.tr("No matching files", "没有匹配的文件")
            };
            b.center(Rect::new(r.x, r.y + 34., r.w, 55.), message, 13., t.muted);
            return;
        }
        let q = self.fields[QUICK].value().trim().to_lowercase();
        let home = std::env::var_os("HOME").map(PathBuf::from);
        let mut y = r.y + 35.;
        for (i, path) in self
            .overlay
            .candidates
            .iter()
            .enumerate()
            .skip(start)
            .take(n)
        {
            if i == start || i == boundary {
                if i != start {
                    b.fill(Rect::new(r.x + 5., y + 2., width - 10., 0.65), edge);
                    y += 3.;
                }
                let heading = if i < boundary {
                    self.tr("Recent Files", "最近文件")
                } else {
                    self.tr("File Results", "文件结果")
                };
                b.label_face(
                    Rect::new(r.x + 25., y - 1., width - 50., 18.),
                    heading,
                    10.,
                    mix(bg, t.fg, 0.8),
                    gpui::font("Open Sans"),
                    0,
                );
                y += 18.;
            }
            let row = Rect::new(r.x + 1., y, width - 2., 40.);
            y += 40.;
            let id = format!("quick:{i}");
            let selected = self.overlay.quick_highlight && self.overlay.quick_index == i;
            let hot = self.hover == id;
            if selected || hot {
                b.fill(
                    row,
                    if selected {
                        t.focus
                    } else {
                        mix(bg, t.fg, 0.07)
                    },
                )
            }
            let ink = if selected { 0xffffff } else { t.fg };
            let muted = if selected {
                mix(ink, t.focus, 0.2)
            } else {
                mix(bg, t.fg, 0.5)
            };
            if path.is_dir() {
                b.icon(Rect::new(r.x + 4., row.y, 18., 25.), "folder", 13., muted)
            }
            let name = storage::name(path);
            b.quick_label(
                Rect::new(r.x + 25., row.y + 1., width - 37., 19.),
                &name,
                &q,
                ink,
            );
            let parent = path.parent().unwrap_or(path);
            let dir =
                if let Some(relative) = home.as_ref().and_then(|h| parent.strip_prefix(h).ok()) {
                    if relative.as_os_str().is_empty() {
                        "~/".into()
                    } else {
                        format!("~/{}/", relative.display())
                    }
                } else {
                    format!("{}/", parent.display().to_string().trim_end_matches('/'))
                };
            b.label_face(
                Rect::new(r.x + 25., row.y + 16., width - 37., 17.),
                &dir,
                11.,
                muted,
                gpui::font("Open Sans"),
                0,
            );
            self.hits.push(Hit { r: row, id });
        }
    }
    pub(super) fn settings_ui(&mut self, b: &mut Brush) {
        let w = self.screen.w;
        let h = self.screen.h;
        let dark = self.theme.dark;
        let (paper, fg, icon, rule, button, selected) = if dark {
            (0x262629, 0xeeeeef, 0xa6a6a8, 0x464649, 0x39393d, 0x49494d)
        } else {
            (0xf5f5f5, 0x303030, 0x797979, 0xdadada, 0xececec, 0xdddee0)
        };
        let side = (w * 190. / 720.).clamp(176., 206.);
        b.fill(self.screen, paper);
        b.fill(Rect::new(side, 0., 1., h), rule);
        self.hit(Rect::new(0., 0., w, 30.), "title");
        self.draw_field(
            b,
            FILTER,
            Rect::new(18., 36., side - 36., 27.),
            self.tr("Search…", "搜索…"),
        );
        let filter = self.fields[FILTER].value().trim().to_lowercase();
        for (i, (en, zh, symbol)) in CATEGORIES.iter().enumerate() {
            let id = format!("category:{i}");
            let y = 85. + 36. * i as f32;
            let row = Rect::new(12., y, side - 24., 32.);
            let active = self.category == i && filter.is_empty();
            if active || self.hover == id {
                b.round(row, 6., if active { selected } else { button })
            }
            let color = if active { fg } else { icon };
            if i == 3 {
                let mark = Rect::new(21., y + 9., 18., 14.);
                b.round(mark, 1.3, color);
                b.bold(Rect::new(mark.x + 2., mark.y, 9., 14.), "M", 9., paper);
                b.icon(
                    Rect::new(mark.x + 10., mark.y, 8., 14.),
                    "arrow.down",
                    9.,
                    paper,
                )
            } else {
                b.icon(Rect::new(18., y, 24., 32.), symbol, 21., color);
            }
            b.label(Rect::new(46., y, side - 60., 32.), self.tr(en, zh), 13., fg);
            self.hit(row, &id)
        }
        if self.category == 1 && filter.is_empty() {
            self.editor_settings(b, side);
            return;
        }
        if self.category == 2 && filter.is_empty() {
            self.image_settings(b, side);
            return;
        }
        if self.category == 3 && filter.is_empty() {
            self.markdown_settings(b, side);
            return;
        }
        if matches!(self.category, 5 | 6) && filter.is_empty() {
            self.general_settings(b, side);
            return;
        }
        if self.category == 4 && filter.is_empty() {
            self.export_settings(b, side);
            return;
        }
        let prefs = &self.prefs;
        let area = Rect::new(side + 1., 0., w - side - 1., h);
        let left = side + 25.;
        let x = left + 16.;
        let right = w - 27.;
        let width = right - x;
        let mut y = 17. - self.settings_scroll;
        let mut section = usize::MAX;
        b.clip(area, |b| {
            for s in SETTINGS {
                let key = s.key;
                if filter.is_empty() {
                    if s.group != self.category {
                        continue;
                    }
                    if matches!(key, "filter" | "articleFilter") {
                        continue;
                    }
                    let service = prefs.get("imageService");
                    if (key == "imagePort" && !matches!(service, "PicGo" | "PicList"))
                        || (matches!(key, "uploader" | "uploaderArgs")
                            && matches!(service, "PicGo" | "PicList" | "iPic"))
                    {
                        continue;
                    }
                } else if !s.en.to_lowercase().contains(&filter)
                    && !s.zh.to_lowercase().contains(&filter)
                    && !key.to_lowercase().contains(&filter)
                {
                    continue;
                }
                let label = prefs.tr(s.en, s.zh);
                let title = match key {
                    "extension" => {
                        prefs.tr("Default File Type / Extension", "默认文件类型 / 扩展名")
                    }
                    "saveOnSwitch" => prefs.tr("Save & Recover", "保存与恢复"),
                    "recent" => prefs.tr("Recent Locations", "最近位置"),
                    "dropFolder" => prefs.tr(
                        "When drop file / folder into Milktown",
                        "拖入文件 / 文件夹时",
                    ),
                    "hidden" => prefs.tr("File Tree / Library", "文件树 / 文件列表"),
                    "sort" => prefs.tr("Sorting", "排序"),
                    "autoSave" => prefs.tr("Automatic Saving", "自动保存"),
                    "eol" => prefs.tr("Line Endings", "换行符"),
                    "pair" => prefs.tr("Writing", "写作"),
                    "indent" => prefs.tr("Indentation", "缩进"),
                    "spell" => prefs.tr("Spelling & Copy", "拼写与复制"),
                    "typewriter" => prefs.tr("Focus & Typewriter", "专注与打字机"),
                    "outlineLevel" => prefs.tr("Outline", "大纲"),
                    "images" => prefs.tr("When Inserting Images", "插入图片时"),
                    "relative" => prefs.tr("Image Syntax", "图片语法"),
                    "imageService" => prefs.tr("Image Upload", "图片上传"),
                    "strict" => prefs.tr("Markdown Syntax", "Markdown 语法"),
                    "codeNumbers" => prefs.tr("Code Blocks", "代码块"),
                    "preserve" => prefs.tr("Line Breaks & Lists", "换行与列表"),
                    "exportTheme" => prefs.tr("Export", "导出"),
                    "page" => prefs.tr("PDF / Print", "PDF / 打印"),
                    "htmlImage" => prefs.tr("HTML & Images", "HTML 与图片"),
                    "theme" => prefs.tr("Themes", "主题"),
                    "font" => prefs.tr("Typography", "排版"),
                    "toolbar" => prefs.tr("Window", "窗口"),
                    "locale" => prefs.tr("Language", "语言"),
                    "open_support" => prefs.tr("Application Data", "应用数据"),
                    _ => "",
                };
                if !title.is_empty() || section != s.group {
                    if section != usize::MAX {
                        y += if key == "saveOnSwitch" { 15. } else { 14. }
                    }
                    let (en, zh, _) = CATEGORIES[s.group];
                    section = s.group;
                    let title = if title.is_empty() {
                        prefs.tr(en, zh)
                    } else {
                        title
                    };
                    b.bold(Rect::new(left, y, width + 10., 24.), title, 13.5, fg);
                    if key == "hidden" {
                        let tw = f32::from(
                            b.line(title, gpui::font(".SystemUIFont").bold(), 13.5, fg)
                                .width(),
                        ) + 9.;
                        b.label(
                            Rect::new(left + tw, y, width - tw + 12., 24.),
                            prefs.tr(
                                "Choose which files appear in the file tree and file library.",
                                "选择在侧边栏中显示的文件。",
                            ),
                            12.,
                            0x6b6eac,
                        );
                    }
                    y += 25.;
                }
                let row_h = if matches!(key, "treeFiles" | "articleFiles") {
                    24.
                } else {
                    27.
                };
                let row = Rect::new(x, y, width, row_h);
                y += row_h;
                if !row.intersects(area) {
                    continue;
                }
                let id = format!("pref:{key}");
                let hover = self.hover == id;
                let mut hit = row;
                if s.choices == "bool" {
                    let r = Rect::new(x, row.y + 7.5, 12., 12.);
                    let on = prefs.on(key);
                    if on {
                        b.round(r, 3., self.theme.focus);
                        b.icon(r.inset(0.7), "checkmark", 10., 0xffffff)
                    } else {
                        b.stroke(
                            r,
                            3.,
                            if dark { button } else { 0xffffff },
                            if hover { fg } else { icon },
                            1.1,
                        )
                    }
                    b.label(Rect::new(x + 20., row.y, width - 27., 27.), label, 13., fg);
                    if matches!(
                        key,
                        "saveOnSwitch"
                            | "recent"
                            | "autoSave"
                            | "ctrlLink"
                            | "online"
                            | "follow"
                            | "pdfOutline"
                            | "strict"
                            | "pair"
                            | "recovery"
                    ) {
                        let r = Rect::new(w - 36., row.y, 24., 27.);
                        b.icon(r, "questionmark.circle", 15., icon);
                        self.hits.push(Hit {
                            r,
                            id: format!("help:{key}"),
                        });
                        hit.w -= 15.
                    }
                } else if s.choices == "action" {
                    let tw = f32::from(b.line(label, gpui::font(".SystemUIFont"), 12., fg).width());
                    let r = Rect::new(x, row.y + 1., (tw + 18.).min(width), 24.);
                    b.stroke(
                        r,
                        4.,
                        if hover {
                            selected
                        } else {
                            if dark { button } else { 0xfafafa }
                        },
                        mix(fg, paper, 0.73),
                        0.8,
                    );
                    b.center(r, label, 12., fg);
                    hit = r
                } else {
                    let select = !matches!(s.choices, "text" | "number");
                    let control = match key {
                        "extension" => width - 12.5,
                        "treeFiles" | "articleFiles" => (width - 122.).min(263.),
                        _ if s.choices == "number" => 96.,
                        _ if s.choices == "text" => width * 0.56,
                        _ => 192.5f32.min(width * 0.56),
                    };
                    let cx = match key {
                        "extension" => x,
                        "treeFiles" | "articleFiles" => x + 73.,
                        _ if select => right + 1. - control,
                        _ => right - control,
                    };
                    let (inset, height) = if select {
                        match key {
                            "extension" => (3., 23.),
                            "treeFiles" | "articleFiles" => (3., 22.),
                            _ => (3.5, 22.),
                        }
                    } else {
                        (2., 22.5)
                    };
                    let r = Rect::new(cx, row.y + inset, control, height);
                    if key != "extension" {
                        b.label(Rect::new(x, row.y, cx - x - 7., row.h), label, 12., fg)
                    }
                    b.stroke(
                        r,
                        4.5,
                        if hover {
                            selected
                        } else if select {
                            button
                        } else {
                            if dark { 0x202022 } else { 0xffffff }
                        },
                        if select {
                            if dark { rule } else { 0xffffff }
                        } else {
                            mix(paper, fg, 0.20)
                        },
                        0.8,
                    );
                    let mut val = prefs.display(s);
                    if !prefs.zh() {
                        val = match (key, val.as_str()) {
                            ("treeFiles" | "articleFiles", "Supported") => {
                                "Supported Files (Markdown & Plain Text)".into()
                            }
                            ("dropFolder", "Link") => "Insert Folder Link".into(),
                            ("dropFile" | "dropImport", "Link") => "Insert File Link".into(),
                            ("dropImport", "Import") => "Import File".into(),
                            _ => val,
                        };
                    }
                    if key == "extension" {
                        val = format!("Markdown (.{val})")
                    }
                    b.label(
                        Rect::new(cx + 9., r.y, control - if select { 27. } else { 14. }, r.h),
                        if val.is_empty() {
                            prefs.tr("Not set", "未设置")
                        } else {
                            &val
                        },
                        if matches!(key, "treeFiles" | "articleFiles") {
                            12.
                        } else if key == "extension" {
                            13.
                        } else {
                            12.5
                        },
                        if val.is_empty() { icon } else { fg },
                    );
                    if select {
                        b.icon(
                            Rect::new(r.right() - 21., r.y, 17., r.h),
                            "chevron.up.chevron.down",
                            12.,
                            fg,
                        )
                    }
                    if matches!(key, "treeFiles" | "articleFiles") && prefs.get(key) == "Custom" {
                        let q = Rect::new(
                            r.right() + 8.,
                            r.y - 2.,
                            (right - r.right() - 8.).min(83.),
                            23.,
                        );
                        b.stroke(
                            q,
                            4.,
                            if dark { button } else { 0xfafafa },
                            mix(fg, paper, 0.73),
                            0.8,
                        );
                        b.center(q, prefs.tr("Configure…", "配置…"), 12., fg);
                        self.hits.push(Hit {
                            r: q,
                            id: if key == "treeFiles" {
                                "pref:filter"
                            } else {
                                "pref:articleFilter"
                            }
                            .into(),
                        });
                        hit.w = r.right() - x;
                    }
                }
                self.hits.push(Hit { r: hit, id })
            }
        });
        if section == usize::MAX {
            b.center(
                area,
                prefs.tr("No matching settings", "未找到匹配项"),
                15.,
                icon,
            )
        }
        self.settings_max = (y + self.settings_scroll + 24. - h).max(0.);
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
                mix(paper, fg, 0.28 * opacity),
            )
        }
    }
    pub(super) fn setting_click(&mut self, key: &str, w: &mut Window, cx: &mut Context<Self>) {
        let Some(s) = SETTINGS.iter().find(|s| s.key == key) else {
            return;
        };
        if self.markdown_popup(key) || self.image_popup(key) || self.general_popup(key) {
            return;
        }
        match s.choices {
            "action" => self.command(key, w, cx),
            "bool" => {
                self.prefs.cycle(s);
                self.apply_prefs(w, cx)
            }
            "text" | "number" => {
                let value = self.prefs.get(key).to_owned();
                self.prompt(
                    &format!("set:{key}"),
                    self.tr(s.en, s.zh),
                    if matches!(key,"filter"|"articleFilter"){
                        self.tr("Separate patterns with commas. Use ! for exclusions.\n*.md, *.txt, !draft-*","使用逗号分隔多个文件名模式，用 ! 排除。\n*.md, *.txt, !草稿*")
                    }else if matches!(key,"uploader"|"uploaderArgs"){
                        self.tr("Use an absolute program path. The app appends image paths and expands ${filename} and ${filepath} in arguments.","程序需使用绝对路径。可在参数中填写 ${filename} 和 ${filepath}，图片路径会自动追加。")
                    }else if matches!(key,"appendHead"|"appendBody"){
                        self.tr("Use static HTML with YAML variables, such as ${title}. Scripts are removed.","支持静态 HTML 和 ${title} 等 YAML 变量。导出时会移除脚本。")
                    }else if matches!(key,"header"|"footer"){
                        self.tr("Variables include ${title}, ${author}, ${filename}, ${date}, ${pageNo} and ${pageCount}.","可用变量有 ${title}、${author}、${filename}、${date}、${pageNo}、${pageCount}。")
                    }else{""},
                    &[("", &value)],
                    self.tr("OK", "确定"),
                    "",
                )
            }
            other => {
                let options = if other == "themes" {
                    Prefs::themes()
                } else {
                    other.split('|').map(str::to_owned).collect()
                };
                let entries = options
                    .iter()
                    .map(|v| {
                        let (id, label) = v
                            .split_once('/')
                            .map_or((v.as_str(), v.as_str()), |(a, b)| (a, self.tr(a, b)));
                        let mut c = Choice::new(&format!("set:{key}:{id}"), label, "");
                        c.checked = self.prefs.get(key) == id;
                        c
                    })
                    .collect();
                self.popup(entries, (self.screen.w - 259., self.mouse.1))
            }
        }
    }
}

impl Editor {
    fn table_picker(&mut self, b: &mut Brush) {
        let t = self.theme.clone();
        let anchor = self
            .hits
            .iter()
            .rev()
            .find(|hit| hit.id == "resize-table")
            .map(|hit| hit.r);
        let caret = self
            .page
            .caret(self.doc.cursor())
            .slide(self.view.x - self.scroll_x, self.view.y - self.scroll);
        let initial = anchor.unwrap_or(caret);
        let cell = ((self.screen.h - 96.) / 10.).clamp(9., 15.);
        let width = 143.;
        let h = cell * 10. + 82.;
        let cx = initial.x + initial.w / 2.;
        let x = (cx - 21.).min(self.screen.w - width - 7.).max(7.);
        let below = initial.bottom() + h + 12. < self.screen.h;
        let y = if below {
            initial.bottom() + 8.
        } else {
            (initial.y - h - 8.).max(7.)
        };
        let pane = Rect::new(x, y, width, h);
        self.overlay.box_rect = pane;
        self.hits.clear();
        self.hit(self.screen, "cancel");
        self.hit(pane, "noop");
        let border = mix(t.fg, t.panel, 0.63);
        b.shadow(pane, 6., 52);
        b.stroke(pane, 6., t.panel, border, 1.);
        let edge = if below { y } else { pane.bottom() };
        if (edge - if below { initial.bottom() } else { initial.y }).abs() <= 10. {
            let x = cx.clamp(x + 15., pane.right() - 15.);
            let direction = if below { -1. } else { 1. };
            for (inset, color) in [(0., border), (1.5, t.panel)] {
                let mut path = gpui::PathBuilder::fill();
                let half = 11. - inset;
                path.move_to(gpui::point(px(x - half), px(edge - direction * 1.5)));
                path.line_to(gpui::point(px(x), px(edge + direction * (10. - inset))));
                path.line_to(gpui::point(px(x + half), px(edge - direction * 1.5)));
                path.close();
                if let Ok(p) = path.build() {
                    b.w.paint_path(p, gpui::rgb(color))
                }
            }
        }
        let left = x + (width - cell * 6.) / 2.;
        let size = self
            .hover
            .strip_prefix("cell-grid:")
            .and_then(|s| s.split_once(','))
            .and_then(|(c, r)| Some((c.parse::<usize>().ok()?, r.parse::<usize>().ok()?)));
        let (cols, rows) = size.unwrap_or_else(|| {
            (
                self.fields[FIRST].value().parse().unwrap_or(0),
                self.fields[SECOND].value().parse().unwrap_or(0),
            )
        });
        for row in 0..10 {
            for col in 0..6 {
                let hit = Rect::new(
                    left + col as f32 * cell,
                    y + 20.5 + row as f32 * cell,
                    cell,
                    cell,
                );
                let on = col < cols && row < rows;
                let color = if on {
                    if t.dark {
                        mix(t.focus, t.panel, if row == 0 { 0.42 } else { 0.66 })
                    } else if row == 0 {
                        0x9dabb9
                    } else {
                        0xcaccf1
                    }
                } else {
                    t.bg
                };
                b.stroke(hit.inset(1.), 0., color, mix(t.fg, t.panel, 0.55), 1.);
                self.hit(hit, &format!("cell-grid:{},{}", col + 1, row + 1));
            }
        }
        b.fill(
            Rect::new(x + 9., pane.bottom() - 50., width - 18., 41.),
            mix(t.panel, t.fg, 0.04),
        );
        b.fill(
            Rect::new(x + 9., pane.bottom() - 50., width - 18., 1.),
            t.rule,
        );
        let top = pane.bottom() - 41.;
        self.draw_field(b, FIRST, Rect::new(x + 14., top, 32., 24.), "");
        b.center(Rect::new(x + 46., top, 11., 24.), "×", 13., t.fg);
        self.draw_field(b, SECOND, Rect::new(x + 57., top, 33., 24.), "");
        self.text_button(
            b,
            Rect::new(x + 96., top + 1., 34., 22.),
            "accept",
            self.tr("OK", "好"),
            true,
        );
    }
}
