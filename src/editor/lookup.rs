//! User-initiated macOS text lookup, local Quick Look, and document proxy actions.
use super::*;

impl Editor {
    pub(super) fn title_choices(&mut self, ancestors: bool) {
        let Some(path) = self.file.path.as_deref() else {
            return;
        };
        let entries = if ancestors {
            path.ancestors()
                .enumerate()
                .map(|(i, p)| {
                    let label = p.file_name().unwrap_or(p.as_os_str()).to_string_lossy();
                    Choice::new(
                        &format!("ancestor:{i}"),
                        &label,
                        if i == 0 { "doc.text" } else { "folder" },
                    )
                })
                .collect()
        } else {
            [
                "rename",
                "move",
                "duplicate",
                "-",
                "reveal",
                "reveal-sidebar",
                "copy-path",
                "properties",
            ]
            .iter()
            .map(|id| self.option(id))
            .collect()
        };
        self.popup(entries, (self.mouse.0, 29.));
    }

    pub(super) fn camera_choices(&mut self, w: &Window) -> Vec<Choice> {
        let mut choices = self.context_services(w, true);
        if !choices.is_empty() {
            choices.push(Choice::separator());
        }
        choices
    }
    pub(super) fn service_choices(&mut self, w: &Window) -> Vec<Choice> {
        self.context_services(w, false)
    }
    fn context_services(&mut self, w: &Window, device: bool) -> Vec<Choice> {
        self.sync_services(w);
        let labels = mac::invoke(
            Some(w),
            "services-options",
            json!({"generation":self.service_generation,"device":device}),
        );
        let prefix = if device {
            "run-service:device"
        } else {
            "run-service"
        };
        let mut choices: Vec<_> = labels
            .as_array()
            .into_iter()
            .flatten()
            .enumerate()
            .filter_map(|(i, label)| {
                Some(Choice::new(
                    &format!("{prefix}:{}:{i}", self.service_generation),
                    label.as_str()?,
                    if device { "camera" } else { "" },
                ))
            })
            .collect();
        if choices.is_empty() && !device {
            let mut row = Choice::new("noop", self.tr("No Services Apply", "无可用服务"), "");
            row.enabled = false;
            choices.push(row);
        }
        choices
    }
    pub(super) fn run_service(&mut self, w: &Window, key: &str) {
        if self.settings
            || self.field.is_some()
            || self.overlay.dialog.is_some()
            || (key == "share-selection" && self.doc.sel.empty())
        {
            return;
        }
        self.sync_services(w);
        let device = key.starts_with("device:");
        let key = key.strip_prefix("device:").unwrap_or(key);
        let sent = if key == "share-selection" {
            mac::invoke(
                Some(w),
                "services-share",
                json!({"generation":self.service_generation,"x":self.mouse.0,"y":self.mouse.1}),
            )
        } else if let Some((generation, slot)) = key.split_once(':')
            && generation.parse::<u64>().ok() == Some(self.service_generation)
            && let Ok(slot) = slot.parse::<usize>()
        {
            mac::invoke(
                Some(w),
                "services-run",
                json!({"slot":slot,"generation":self.service_generation,"device":device}),
            )
        } else {
            return;
        };
        if sent != true {
            self.notify(self.tr("Service unavailable", "服务不可用"));
        }
    }
    pub(super) fn pressure(
        &mut self,
        event: &gpui::MousePressureEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let force = matches!(event.stage, gpui::PressureStage::Force);
        if force && !self.pressed {
            self.lookup_at((event.position.x.into(), event.position.y.into()), w, cx);
        }
        self.pressed = force;
    }

    pub(super) fn lookup_at(&mut self, point: (f32, f32), w: &mut Window, cx: &mut Context<Self>) {
        if self.settings
            || self.overlay.dialog.is_some()
            || self.overlay.popup.is_some()
            || self.plain_compare.is_some()
            || !self.view.contains(point.0, point.1)
            || self.field.is_some()
        {
            return;
        }
        let p = self.mouse_offset(point.0, point.1);
        self.drag = None;
        self.lookup(p, w, cx);
    }

    pub(super) fn lookup(&mut self, p: usize, w: &mut Window, cx: &mut Context<Self>) {
        if self.settings || self.field.is_some() {
            return;
        }
        let selected = self.doc.sel.range();
        let has_selection = !selected.is_empty() && (selected.start..=selected.end).contains(&p);
        if !has_selection && let Some(link) = self.local_link(p) {
            if let Some(path) = self.image_path(&link).filter(|path| path.is_file())
                && w.can_preview_files()
            {
                if !self.test {
                    w.preview_file(&path, &Command::from("look-up"));
                }
                return;
            }
            let pos = self
                .page
                .caret(p)
                .slide(self.view.x - self.scroll_x, self.view.y - self.scroll);
            self.doc.to(p, false);
            self.layout_dirty = true;
            let mut open = self.option("open-link");
            open.label = link.chars().take(75).collect();
            if link.chars().count() > 75 {
                open.label.push('…')
            }
            self.popup(
                vec![open, self.option("copy-link")],
                (pos.x, pos.bottom() + 5.),
            );
            cx.notify();
            return;
        }
        let selection = if has_selection {
            selected
        } else {
            let l = &self.doc.index.lines[self.doc.line(p)];
            let at = self.doc.to_utf16(p) - self.doc.to_utf16(l.start);
            let word = mac::call("word-range", json!({"text":l.raw,"index":at}));
            if let (Some(start), Some(end)) = (word[0].as_u64(), word[1].as_u64()) {
                let base = self.doc.to_utf16(l.start);
                self.doc
                    .byte_range(base + start as usize..base + end as usize)
            } else {
                self.doc.word(p)
            }
        };
        if selection.is_empty() || selection.len() > 8192 {
            return;
        }
        let text = self.doc.slice(selection.clone());
        if text.trim().is_empty() {
            return;
        }
        let location = self
            .page
            .caret(selection.start)
            .slide(self.view.x - self.scroll_x, self.view.y - self.scroll);
        self.doc.select(selection);
        self.layout_dirty = true;
        if !self.test {
            mac::invoke(
                Some(w),
                "definition",
                json!({"text":text,"x":location.x,"y":location.y+location.h*0.8}),
            );
        }
        cx.notify();
    }
}

impl Editor {
    pub(super) fn contact_choices(&self) -> Vec<Choice> {
        [
            ("any", "Contacts…", "联系人…", "person.crop.circle"),
            ("name", "Full Name…", "姓名…", "person"),
            ("email", "Email Address…", "电子邮件地址…", "envelope"),
            ("phone", "Phone Number…", "电话号码…", "phone"),
            (
                "address",
                "Mailing Address…",
                "邮寄地址…",
                "mappin.and.ellipse",
            ),
            ("organization", "Organization…", "组织…", "building.2"),
            ("url", "Website…", "网站…", "link"),
            ("birthday", "Birthday…", "生日…", "calendar"),
        ]
        .into_iter()
        .map(|(id, en, zh, icon)| Choice::new(&format!("pick-contact:{id}"), self.tr(en, zh), icon))
        .collect()
    }
    pub(super) fn pick_contact(&mut self, w: &Window, key: &str) {
        if self.field.is_some()
            || self.input_blocked()
            || self.doc.marked.is_some()
            || self.jobs.iter().any(|j| j.action == "pick-contact")
        {
            return;
        }
        let caret = self
            .page
            .caret(self.doc.cursor())
            .slide(self.view.x - self.scroll_x, self.view.y - self.scroll);
        let args = json!({"field":key,"x":caret.x.clamp(self.view.x,self.view.right()),"y":caret.y.clamp(self.view.y,self.view.bottom()),"height":caret.h});
        self.spawn_job(w, "pick-contact", "pick-contact", args);
    }
    pub(super) fn finish_contact(
        &mut self,
        job: Job,
        value: &Value,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.field.is_some() || self.input_blocked() || self.overlay.quick {
            return;
        }
        if let Some(field) = value["text"].as_str()
            && insert_contact(&mut self.doc, job.rev, job.selection, field)
        {
            self.changed(true, w, cx)
        }
    }
}
fn insert_contact(doc: &mut Document, generation: u64, selection: Selection, field: &str) -> bool {
    if doc.index.generation != generation
        || doc.sel != selection
        || doc.readonly
        || doc.marked.is_some()
        || field.is_empty()
    {
        return false;
    }
    doc.insert(field);
    true
}
#[cfg(test)]
mod autofill_tests {
    use super::*;
    #[test]
    fn insert_field_preserves_history_and_does_not_follow_the_cursor() {
        let mut d = Document::new("邮寄至：**联系人**\n");
        let index = d.source().find("联系人").unwrap();
        d.select(index..index + "联系人".len());
        let before = d.index.generation;
        let original = d.sel;
        let field = "East Bay\n25 Apple Rd";
        assert!(insert_contact(&mut d, before, original, field));
        assert_eq!(d.source(), "邮寄至：**East Bay\n25 Apple Rd**\n");
        d.undo(false);
        assert_eq!(d.source(), "邮寄至：**联系人**\n");
        assert!(!insert_contact(&mut d, before, original, field));
        let now = d.index.generation;
        d.to(0, false);
        assert!(!insert_contact(&mut d, now, original, field));
        d.readonly = true;
        let here = d.sel;
        assert!(!insert_contact(&mut d, now, here, field));
        d.readonly = false;
        d.marked = Some(0..0);
        assert!(!insert_contact(&mut d, now, here, field));
        assert_eq!(d.source(), "邮寄至：**联系人**\n");
    }
}
