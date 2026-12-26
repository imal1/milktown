use super::*;

impl Editor {
    pub(super) fn location_menu(&mut self) {
        let mut choices = Vec::new();
        for (id, en, zh) in [
            ("root-new", "New File", "新建文件"),
            ("search", "Search", "搜索"),
            ("root-reveal", "Reveal in Finder", "在访达中显示"),
            ("folder", "Open Folder…", "打开文件夹…"),
            ("root-refresh", "Refresh Folder", "刷新文件夹"),
            ("loc-sort:Group", "Group by Folder", "按文件夹分组"),
            ("loc-sort:Natural", "Natural Order", "自然顺序"),
            ("loc-sort:Name", "Name", "名称"),
            ("loc-sort:Modified", "Date Modified", "修改日期"),
            ("loc-sort:Created", "Date Created", "创建日期"),
        ] {
            let mut c = Choice::new(id, self.tr(en, zh), "");
            if matches!(id, "root-reveal" | "root-refresh") {
                c.enabled = self.file.folder.is_some();
            }
            if let Some(value) = id.strip_prefix("loc-sort:") {
                c.checked = if value == "Group" {
                    self.prefs.on("groupFolders")
                } else {
                    self.prefs.get("sort") == value
                };
            }
            choices.push(c);
        }
        let pins = storage::pinned();
        for location in storage::recent_and_pinned() {
            let pin = pins.contains(&location);
            if !pin && !location.is_dir() {
                continue;
            }
            let id = format!("location:{}", location.display());
            let mut c = Choice::new(
                &id,
                &storage::name(&location),
                if pin { "pin.fill" } else { "folder" },
            );
            c.checked = self.file.folder.as_ref() == Some(&location);
            choices.push(c)
        }
        self.popup(choices, (4., self.screen.h - 2.));
        if let Some(panel) = self.overlay.popup.as_mut() {
            panel.locations = true
        }
    }
    pub(super) fn location_tip(&self) -> Option<String> {
        let panel = self.overlay.popup.as_ref()?;
        let id = &self.hover;
        if let Some((prefix, _)) = id.split_once(':') {
            return match prefix {
                "loc-sort" => panel
                    .items
                    .iter()
                    .find(|it| &it.id == id)
                    .map(|it| it.label.clone()),
                "loc-pin" => Some(self.tr("Pin", "固定").into()),
                "loc-unpin" => Some(self.tr("Unpin", "取消固定").into()),
                "loc-remove" => Some(self.tr("Remove from List", "从列表移除").into()),
                "location" => Some(id[9..].to_owned()),
                _ => None,
            };
        }
        None
    }
    pub(super) fn location_panel(&mut self, b: &mut Brush) {
        let t = &self.theme;
        let bg = t.aside;
        let fg = t.fg;
        let focus = if t.dark { t.focus } else { 0x418fd0 };
        let line = mix(bg, fg, 0.08);
        let muted = mix(bg, fg, 0.60);
        let panel = self.overlay.popup.as_mut().unwrap();
        let h = panel.height();
        let height = h.min(self.screen.h - 12.);
        let r = Rect::new(
            4.,
            self.screen.h - 2. - height,
            self.side.width - 8.,
            height,
        );
        panel.rect = r;
        panel.scroll = panel.scroll.clamp(0., (h - height).max(0.));
        self.hits.push(Hit {
            r,
            id: "noop".into(),
        });
        b.shadow(r, 5., 46);
        b.stroke(r, 5., bg, line, 0.85);
        let y = r.y - panel.scroll;
        let hits = &mut self.hits;
        let clip = r.inset(1.);
        let prefs = &self.prefs;
        let hover = &self.hover;
        let mouse = self.mouse;
        b.clip(clip, |b| {
            let label = |b: &mut Brush, rect: Rect, s: &str, pt: f32, ink: u32| {
                b.label_face(rect, s, pt, ink, gpui::font("Open Sans"), 0)
            };
            let mut hit = |row: Rect, id: &str| {
                let top = clip.y.max(row.y);
                let bottom = clip.bottom().min(row.bottom());
                if bottom > top {
                    hits.push(Hit {
                        r: Rect::new(row.x, top, row.w, bottom - top),
                        id: id.into(),
                    })
                }
            };
            let left = r.x + 8.;
            label(
                b,
                Rect::new(left, y + 4., r.w - 35., 26.),
                prefs.tr("Action", "操作"),
                13.,
                fg,
            );
            let close = Rect::new(r.right() - 27., y + 3., 24., 24.);
            b.icon(
                close,
                "xmark.circle",
                15.,
                if hover == "location-close" {
                    focus
                } else {
                    muted
                },
            );
            hit(close, "location-close");
            b.fill(Rect::new(clip.x, y + 150., clip.w, 1.), line);
            b.fill(Rect::new(clip.x, y + 181., clip.w, 1.), line);
            if r.w >= 196. {
                label(
                    b,
                    Rect::new(left, y + 150., r.w - 146., 24.),
                    prefs.tr("Sort", "排序"),
                    13.,
                    fg,
                );
            }
            label(
                b,
                Rect::new(left, y + 181., r.w - 18., 24.),
                prefs.tr("Recent Locations", "最近位置"),
                13.,
                fg,
            );
            for (i, item) in panel.items.iter().enumerate() {
                let pos = y + panel.item_offset(i);
                let row = if (5..10).contains(&i) {
                    Rect::new(r.right() - 11. - (10 - i) as f32 * 25., pos + 5., 22., 22.)
                } else {
                    Rect::new(clip.x, pos, clip.w, 24.)
                };
                if !row.intersects(clip) {
                    continue;
                }
                let hot = (panel.keyboard && panel.hot == i)
                    || row.contains(mouse.0, mouse.1) && hover != "locations";
                if item.enabled {
                    hit(row, &item.id)
                }
                if (5..10).contains(&i) {
                    if item.checked || hot {
                        b.round(row, 2., mix(bg, fg, if hot { 0.11 } else { 0.065 }))
                    }
                    let c = if item.checked {
                        focus
                    } else {
                        mix(bg, fg, 0.40)
                    };
                    if i == 5 {
                        b.icon(row, "archivebox", 15., c);
                        continue;
                    }
                    let up = prefs.on("reverse") ^ (i == 6 || i == 7);
                    b.icon(
                        Rect::new(row.x, row.y, 9., row.h),
                        if up { "arrow.up" } else { "arrow.down" },
                        11.,
                        c,
                    );
                    if i == 7 {
                        b.center(Rect::new(row.x + 8., row.y, 13., row.h), "A", 12., c)
                    } else {
                        b.icon(
                            Rect::new(row.x + 8., row.y, 14., row.h),
                            match i {
                                6 => "eye",
                                8 => "clock",
                                _ => "doc",
                            },
                            12.,
                            c,
                        )
                    }
                    continue;
                }
                let ink = if item.enabled { fg } else { muted };
                if hot && item.enabled {
                    b.fill(row, mix(bg, fg, 0.07))
                }
                if let Some(path) = item.id.strip_prefix("location:") {
                    let pin = item.icon == "pin.fill";
                    b.icon(
                        Rect::new(r.x + 18., row.y, 18., 24.),
                        &item.icon,
                        13.,
                        if pin { focus } else { ink },
                    );
                    label(
                        b,
                        Rect::new(
                            r.x + 36.,
                            row.y - 1.,
                            r.w - if hot { 84. } else { 60. },
                            23.,
                        ),
                        &item.label,
                        13.,
                        ink,
                    );
                    if hot {
                        for (step, (action, symbol)) in [
                            ("loc-remove", "trash"),
                            if pin {
                                ("loc-unpin", "pin.slash.fill")
                            } else {
                                ("loc-pin", "pin.fill")
                            },
                        ]
                        .into_iter()
                        .enumerate()
                        {
                            let cell = Rect::new(
                                r.right() - 24. - step as f32 * 17.,
                                row.y - 1.,
                                17.,
                                row.h,
                            );
                            let id = format!("{action}:{path}");
                            let c = if id == *hover { focus } else { muted };
                            b.icon(
                                cell,
                                symbol,
                                if action == "loc-pin" { 14.5 } else { 13. },
                                c,
                            );
                            hit(cell, &id)
                        }
                    } else if item.checked {
                        b.round(Rect::new(r.right() - 19., row.y + 6., 7., 7.), 3.5, focus);
                    }
                } else {
                    label(
                        b,
                        Rect::new(r.x + 20., row.y, r.w - 28., 23.),
                        &item.label,
                        13.,
                        ink,
                    )
                }
            }
        });
    }
}
