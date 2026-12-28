use super::*;
use std::fs;
pub fn quit_next(cx: &mut App) {
    if !cx.global::<Runtime>().quitting {
        return;
    }
    // Resolve unsaved documents before closing the first window. Cancelling
    // the final sheet must leave every other editor and tab open as well.
    let windows = cx
        .windows()
        .into_iter()
        .filter_map(|w| w.downcast::<Editor>())
        .collect::<Vec<_>>();
    for h in &windows {
        if let Ok(ed) = h.read(cx)
            && ed.doc.dirty()
            && !cx
                .global::<Runtime>()
                .quit_decisions
                .contains(&(h.window_id(), ed.doc.index.generation))
        {
            let _ = h.update(cx, |ed, w, cx| {
                w.activate_window();
                ed.pending = Some(Pending::Quit);
                ed.approve_transition(w, cx);
            });
            return;
        }
    }
    if let Err(error) = save_session(cx) {
        eprintln!("Could not write session: {error}")
    }
    for h in windows {
        let _ = h.update(cx, |ed, w, cx| {
            ed.will_close(cx);
            w.set_window_edited(false);
            w.remove_window();
        });
    }
    cx.defer(|cx| {
        if let Some(prepared) = cx.global_mut::<Runtime>().pending_update.take() {
            let relaunch = !cx.global::<Runtime>().test;
            if let Err(error) = crate::update::spawn_apply_and_relaunch(&prepared, relaunch) {
                eprintln!("Could not apply update: {error}");
                prepared.cleanup();
            }
        }
        mac::call("services-approved", json!({}));
        cx.quit()
    })
}
impl Editor {
    pub(super) fn spawn_job(&mut self, w: &Window, action: &str, op: &str, args: Value) {
        let id = mac::start(Some(w), op, args);
        self.jobs.push(Job {
            id,
            action: action.into(),
            rev: self.doc.index.generation,
            selection: self.doc.sel,
        });
    }
    pub(super) fn panel(&mut self, action: &str, name: Option<&str>, w: &Window) {
        let directory = action
            .starts_with("export-")
            .then(|| {
                crate::export::profiles::folder(
                    &self.prefs,
                    self.file.path.as_deref(),
                    self.last_export.as_ref().and_then(|(_, p)| p.as_deref()),
                )
            })
            .flatten();
        let args = json!({"name":name,"dir":directory.as_ref().or(self.file.folder.as_ref()),"folder":action=="folder","both":action=="open","multiple":matches!(action,"open"|"import"|"image-local")});
        self.spawn_job(
            w,
            action,
            if name.is_some() {
                "savePanel"
            } else {
                "openPanel"
            },
            args,
        );
    }
    fn remember(&mut self, path: &Path) {
        if !self.test && self.prefs.on("recent") {
            storage::remember(path, true);
            mac::call("recent", json!({"path":path}));
        }
        self.menu_state = 0;
    }
    pub(super) fn new_window(&self, start: Start, tab: bool, w: &Window, cx: &mut Context<Self>) {
        let parent = if tab {
            mac::invoke(Some(w), "window", json!({}))
                .as_i64()
                .unwrap_or(0)
        } else {
            0
        };
        cx.defer(move |app| launch(app, start, parent))
    }
    pub(super) fn goto(&mut self, p: usize, w: &mut Window, cx: &mut Context<Self>) {
        self.field = None;
        self.side.keyboard = false;
        self.doc.to(
            if self.modes.source {
                p
            } else {
                self.doc.content_position(p)
            },
            false,
        );
        self.changed(false, w, cx);
        self.selection_to_restore = Some((self.doc.cursor(), self.view.h * 0.12))
    }
    fn go_after(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some((path, target)) = self.jump_after.take()
            && self.file.path.as_ref() == Some(&path)
        {
            match target {
                Destination::Offset(pos) => self.goto(pos, w, cx),
                Destination::Anchor(id) => self.jump_anchor(&id, w, cx),
            }
        }
    }
    pub(super) fn other_document(
        path: &Path,
        w: &Window,
        cx: &App,
    ) -> Option<gpui::WindowHandle<Editor>> {
        cx.windows()
            .into_iter()
            .filter(|h| h.window_id() != w.window_handle().window_id())
            .filter_map(|h| h.downcast::<Editor>())
            .find(|h| {
                h.read(cx)
                    .is_ok_and(|ed| ed.file.path.as_deref() == Some(path))
            })
    }
    pub(super) fn open_path(&mut self, path: PathBuf, w: &mut Window, cx: &mut Context<Self>) {
        let path = storage::canonical(&path);
        if path.is_dir() {
            self.file.folder = Some(path.clone());
            self.side.expanded.clear();
            self.switch_side(SideKind::Files);
            self.remember(&path);
            cx.notify();
            return;
        }
        if let Err(e) = std::fs::metadata(&path) {
            self.open_failed(&path, false, None, &e);
            return;
        }
        if self.file.path.as_ref() == Some(&path) {
            self.go_after(w, cx);
            return;
        }
        if let Some(handle) = Self::other_document(&path, w, cx) {
            let target = self.jump_after.take();
            cx.defer(move |app| {
                let _ = handle.update(app, |ed, w, cx| {
                    ed.jump_after = target;
                    ed.go_after(w, cx);
                    w.activate_window();
                    cx.notify();
                });
            });
            return;
        }
        if self.settings {
            self.new_window(Start::Path(path), false, w, cx);
            return;
        }
        if self.doc.dirty() {
            self.pending = Some(Pending::Open(path));
            self.approve_transition(w, cx);
            return;
        }
        self.load_path(&path, false, w, cx)
    }
    fn load_path(&mut self, p: &Path, preserve: bool, w: &mut Window, cx: &mut Context<Self>) {
        let encoding = preserve.then(|| self.file.encoding.clone());
        self.load_encoding(p, preserve, encoding.as_deref(), w, cx)
    }
    fn load_encoding(
        &mut self,
        p: &Path,
        preserve: bool,
        encoding: Option<&str>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match self.file.load_as(p, encoding) {
            Ok(mut doc) => {
                self.pending_syntax.apply(&mut self.prefs);
                doc.apply_markdown(&self.prefs);
                if preserve {
                    doc.select(self.doc.sel)
                } else {
                    if !self.modes.source {
                        doc.to(doc.content_position(0), false)
                    }
                    self.scroll = 0.;
                    self.scroll_x = 0.;
                    self.side.folded.clear()
                }
                if self.file.encoding != "UTF-8" {
                    self.notify(format!("{} · {}", storage::name(p), self.file.encoding))
                }
                if let Some(player) = self.player.take() {
                    player.release(w)
                }
                self.help_title = None;
                self.detached = None;
                if !preserve {
                    self.spelling = spelling::Spelling::default();
                }
                self.doc = doc;
                self.field = None;
                self.side.refresh = true;
                self.side.keyboard = false;
                self.selection_to_restore = None;
                self.media.clear();
                self.overlay = ModalState::default();
                self.context_path = None;
                self.stats_version.0 = u64::MAX;
                self.last_title.clear();
                self.last_export = None;
                self.search.matches.clear();
                self.layout_dirty = true;
                self.need_caret = false;
                self.search.visible = false;
                self.reset_blink();
                w.notify_text_input_changed(&self.focus);
                if !preserve {
                    self.remember(p)
                }
                self.go_after(w, cx);
            }
            Err(e) => self.open_failed(p, preserve, encoding, &e),
        }
        cx.notify();
    }
    pub(super) fn request_close(&mut self, w: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.doc.dirty() {
            self.pending = Some(Pending::Close);
            self.approve_transition(w, cx);
            false
        } else {
            self.will_close(cx);
            true
        }
    }
    fn will_close(&mut self, cx: &mut Context<Self>) {
        self.file.discard();
        if let Some(p) = self.file.path.clone() {
            cx.global_mut::<Runtime>().closed.push(p)
        }
        if let Some(token) = self.side.cancel.take() {
            token.store(true, std::sync::atomic::Ordering::Relaxed)
        }
        self.updates.cleanup(&mut self.jobs);
    }
    pub(super) fn cancel_pending(&mut self, cx: &mut Context<Self>) {
        self.pending = None;
        self.jump_after = None;
        cx.global_mut::<Runtime>().quit_decisions.clear();
        cx.global_mut::<Runtime>().quitting = false;
        if let Some(prepared) = cx.global_mut::<Runtime>().pending_update.take() {
            prepared.cleanup();
        }
    }
    pub(super) fn approve_transition(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if !self.doc.dirty() {
            self.finish_pending(w, cx);
            return;
        }
        if matches!(self.pending, Some(Pending::Open(_)))
            && self.prefs.on("saveOnSwitch")
            && self.file.path.is_some()
            && !self.file.external()
            && !self.doc.readonly
        {
            self.save_document(false, w, cx);
            return;
        }
        if matches!(self.pending, Some(Pending::Reload)) {
            self.prompt(
                "discard",
                self.tr("Revert to the saved version?", "恢复到上次保存的版本？"),
                self.tr(
                    "Unsaved changes will be lost.",
                    "将丢失所有尚未保存的更改。",
                ),
                &[],
                self.tr("Revert", "恢复"),
                "",
            )
        } else {
            let title = if self.prefs.zh() {
                format!("要存储对“{}”的更改吗？", self.title())
            } else {
                format!("Save changes to “{}”?", self.title())
            };
            self.prompt(
                "pending",
                &title,
                self.tr(
                    "Your changes will be lost if you don’t save them.",
                    "如果不存储，所做的更改将会丢失。",
                ),
                &[],
                self.tr("Save", "存储"),
                self.tr("Don’t Save", "不存储"),
            )
        }
        cx.notify()
    }
    pub(super) fn finish_pending(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        match self.pending.take() {
            Some(Pending::Share) => self.share_document(w),
            Some(Pending::Open(path)) => self.load_path(&path, false, w, cx),
            Some(Pending::Encoding(enc)) => {
                if let Some(path) = self.file.path.clone() {
                    self.load_encoding(&path, true, (enc != "Auto").then_some(enc.as_str()), w, cx)
                }
            }
            Some(Pending::Reload) => {
                if let Some(path) = self.file.path.clone() {
                    self.load_path(&path, true, w, cx)
                }
            }
            Some(Pending::Close) => {
                self.will_close(cx);
                w.remove_window()
            }
            Some(Pending::Quit) => {
                cx.global_mut::<Runtime>()
                    .quit_decisions
                    .insert((w.window_handle().window_id(), self.doc.index.generation));
                cx.defer(quit_next)
            }
            _ => (),
        }
    }
    pub(super) fn share_document(&mut self, w: &Window) {
        if self.file.path.is_none() || self.doc.dirty() {
            self.prompt(
                "share-save",
                self.tr("Save before sharing?", "共享前存储文稿？"),
                self.tr(
                    "The saved Markdown file will open in the system sharing panel.",
                    "存储后将在系统共享面板打开该 Markdown 文件。",
                ),
                &[],
                self.tr("Save…", "存储…"),
                "",
            );
            return;
        }
        if self.file.external() {
            self.notify(self.tr(
                "The file changed on disk. Reopen it before sharing.",
                "磁盘上的文件已更改，请先重新打开再共享。",
            ));
            return;
        }
        if mac::invoke(Some(w), "services-share", json!({"path":self.file.path})) != true {
            self.notify(self.tr("Couldn’t open the sharing panel", "无法打开共享面板"));
        }
    }
    pub(super) fn save_document(&mut self, as_new: bool, w: &mut Window, cx: &mut Context<Self>) {
        if !as_new && let Some(path) = self.file.path.clone() {
            self.save_to(&path, false, w, cx);
            return;
        }
        let mut name = self.title();
        if self.file.path.is_none() {
            if let Some((_, _, title)) = self.doc.index.outline_with(self.prefs.features()).first()
            {
                name = title.replace(['/', ':'], "-").chars().take(75).collect()
            }
            name = format!("{name}.{}", self.prefs.get("extension"));
        }
        self.panel("save", Some(&name), w)
    }
    fn check_conflict(&mut self) {
        self.file.conflict = true;
        if self.overlay.dialog.is_some() {
            return;
        }
        let exists = self.file.path.as_ref().is_some_and(|p| p.is_file());
        self.prompt(
            "conflict",
            if exists {
                self.tr("This file changed on disk", "磁盘上的文件已被修改")
            } else {
                self.tr("This file was moved or deleted", "原文件已被移动或删除")
            },
            self.tr(
                "Save a copy to keep both versions. Overwriting replaces the file on disk.",
                "另存为可保留两个版本，覆盖会替换磁盘上的内容。",
            ),
            &[],
            self.tr("Save As…", "另存为…"),
            self.tr("Overwrite", "覆盖"),
        )
    }
    pub(super) fn save_to(
        &mut self,
        path: &Path,
        force: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let target = storage::canonical(path);
        let moved = if !force && self.file.path.as_ref() == Some(&target) {
            self.follow_external_move(w, cx)
        } else {
            None
        };
        let path = moved.as_deref().unwrap_or(path);
        let same = moved.is_some() || self.file.path.as_ref() == Some(&target);
        if !same && Self::other_document(&target, w, cx).is_some() {
            self.notify(self.tr(
                "Already open in another window. Choose a different name.",
                "另一窗口已打开此文稿，请选择其他名称。",
            ));
            self.cancel_pending(cx);
            cx.notify();
            return;
        }
        if same && !force && self.file.external() {
            self.check_conflict();
            cx.notify();
            return;
        }
        if self.prefs.on("finalNewline")
            && !self.doc.readonly
            && !self.doc.is_empty()
            && self.doc.slice(self.doc.len() - 1..self.doc.len()) != "\n"
        {
            let p = self.doc.len();
            let old = self.doc.sel;
            self.doc.replace(p..p, self.doc.eol);
            self.doc.select(old);
            self.changed(true, w, cx)
        }
        if path.exists() && (!same || self.doc.dirty() || force) && !self.test {
            mac::call("version", json!({"path":path}));
        }
        match self.file.save(&mut self.doc, path, force) {
            Ok(()) => {
                if !same {
                    self.detached = None;
                    self.help_title = None;
                    self.media.clear();
                    self.layout_dirty = true;
                    self.side.refresh = true;
                    self.last_title.clear();
                    self.stats_version.0 = u64::MAX
                }
                self.remember(path);
                self.finish_pending(w, cx)
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => self.check_conflict(),
            Err(e) => {
                self.notify(e.to_string());
                self.cancel_pending(cx)
            }
        }
        cx.notify()
    }
    fn follow_external_move(&mut self, w: &mut Window, cx: &mut Context<Self>) -> Option<PathBuf> {
        let old = self.file.path.clone()?;
        let relocated = self.file.moved_to()?;
        if Self::other_document(&relocated, w, cx).is_some() {
            return None;
        }
        self.path_changed(&old, Some(&relocated), w, cx);
        self.notify(format!(
            "{}  {}",
            self.tr("File moved to", "文稿已移至"),
            relocated.display()
        ));
        Some(relocated)
    }
    pub(super) fn monitor_file(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.doc.marked.is_some()
            || self.pending.is_some()
            || self.overlay.dialog.is_some()
            || cx.global::<Runtime>().quitting
        {
            return;
        }
        if self.file.external() && !self.file.conflict {
            self.follow_external_move(w, cx);
        }
        if self.file.external() && !self.file.conflict {
            if let Some(path) = self.file.path.clone()
                && path.is_file()
                && !self.doc.dirty()
            {
                self.load_path(&path, true, w, cx);
                if self.file.external() {
                    // A failed decode must leave the original text intact.
                    // Stop automatically reopening the same failed revision.
                    self.file.conflict = true;
                } else if self.overlay.dialog.is_none() {
                    self.notify(self.tr("Reloaded from disk", "已载入外部修改"));
                }
                return;
            }
            self.check_conflict();
            cx.notify();
        }
        if self.prefs.on("recovery")
            && let Err(err) = self.file.checkpoint(&self.doc)
        {
            self.notify(err.to_string());
            cx.notify()
        }
        if self.doc.dirty()
            && self.prefs.on("autoSave")
            && !self.doc.readonly
            && !self.file.conflict
            && self.doc.last_edit.elapsed().as_millis() > 900
            && let Some(path) = self.file.path.clone()
        {
            self.save_to(&path, false, w, cx);
        }
    }
    fn jump_anchor(&mut self, id: &str, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(pos) = self.doc.index.anchor_with(id, self.prefs.features()) {
            self.goto(pos, w, cx)
        } else {
            self.notify(self.tr("Heading or anchor not found", "未找到标题或锚点"))
        }
    }
    pub(super) fn open_link(&mut self, link: &str, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = link.strip_prefix('#') {
            self.jump_anchor(id, w, cx);
            return;
        }
        if let Some(mut path) = storage::local_path(link, self.file.path.as_deref(), None) {
            if !path.exists()
                && path.extension().is_none()
                && let Some(p) = [
                    self.prefs.get("extension"),
                    "md",
                    "markdown",
                    "mdown",
                    "txt",
                ]
                .into_iter()
                .map(|ext| path.with_extension(ext))
                .find(|p| p.is_file())
            {
                path = p
            }
            if path.is_dir() {
                self.open_path(path, w, cx)
            } else if path.is_file() && storage::markdown(&path) {
                let path = storage::canonical(&path);
                self.jump_after = link
                    .split_once('#')
                    .map(|(_, id)| (path.clone(), Destination::Anchor(id.into())));
                self.open_path(path, w, cx);
            } else if path.is_file() {
                mac::call("reveal", json!({"path":path}));
            } else if !path.exists()
                && path.file_name().is_some()
                && (path.extension().is_none() || storage::markdown(&path))
            {
                if path.extension().is_none() {
                    path.set_extension(self.prefs.get("extension"));
                }
                let path = storage::canonical(&path);
                self.prompt(
                    "new-link-target",
                    self.tr("Create the linked file?", "创建链接指向的文件？"),
                    &path.to_string_lossy(),
                    &[],
                    self.tr("Create", "创建"),
                    "",
                );
                self.overlay.link_target = Some(path);
            } else {
                self.notify(self.tr("File not found", "找不到文件"))
            }
        } else if !mac::browse(link) {
            self.notify(self.tr("Cannot open this link", "无法打开此链接"))
        }
    }
    pub(super) fn create_link_target(
        &mut self,
        path: PathBuf,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Only create a document after the user confirms the path. Never
        // overwrite a file that appeared while the prompt was visible.
        let create = || -> std::io::Result<()> {
            if let Some(dir) = path.parent() {
                fs::create_dir_all(dir)?;
            }
            fs::File::create_new(&path)?;
            Ok(())
        };
        match create() {
            Ok(()) => {
                self.side.refresh = true;
                self.open_path(path, w, cx)
            }
            Err(e) => self.notify(e.to_string()),
        }
    }
    pub(super) fn fs_action(
        &mut self,
        id: &str,
        name: &str,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let path = if id == "rename" {
            self.file.path.clone()
        } else {
            self.context_path
                .clone()
                .or_else(|| self.file.folder.clone())
        };
        let Some(path) = path else { return };
        let root = if path.is_dir() {
            path.as_path()
        } else {
            path.parent().unwrap_or(&path)
        };
        if name.is_empty() || name.contains(['/', ':', '\0']) || matches!(name, "." | "..") {
            self.notify(self.tr("Invalid name", "名称无效"));
            return;
        }
        if matches!(id, "rename" | "side-rename") {
            self.relocate(&path, &path.with_file_name(name), w, cx);
            return;
        }
        if id == "new-folder" {
            if let Err(e) = fs::create_dir(root.join(name)) {
                self.notify(e.to_string())
            }
        } else {
            let mut new = root.join(name);
            if new.extension().is_none() {
                new.set_extension(self.prefs.get("extension"));
            }
            match fs::File::create_new(&new) {
                Ok(_) => self.open_path(new, w, cx),
                Err(e) => self.notify(e.to_string()),
            }
        }
        self.side.refresh = true
    }
    fn update_paths(&mut self, old: &Path, new: Option<&Path>) {
        let update = |path: &mut Option<PathBuf>| {
            if let Some(p) = path
                && p.starts_with(old)
            {
                *path = new.and_then(|dest| storage::moved_path(p, old, dest));
            }
        };
        if let Some(dest) = new
            && let Some((path, saved, revision, dirty)) = &self.detached
            && self.file.path.is_none()
            && path.starts_with(dest)
            && saved.is_some()
            && storage::stamp(path) == *saved
        {
            self.file.relink(path.clone());
            self.file.saved = saved.clone();
            if !dirty && self.doc.revision == *revision {
                self.doc.did_save()
            }
            self.last_title.clear();
            self.layout_dirty = true;
            self.detached = None;
            self.media.clear();
            if self.prefs.on("recovery")
                && let Err(err) = self.file.checkpoint(&self.doc)
            {
                self.notify(err.to_string())
            }
        }
        update(&mut self.file.folder);
        update(&mut self.context_path);
        self.side.expanded = std::mem::take(&mut self.side.expanded)
            .into_iter()
            .filter_map(|p| {
                let mut item = Some(p);
                update(&mut item);
                item
            })
            .collect();
        if let Some(path) = self.file.path.as_ref()
            && path.starts_with(old)
        {
            if let Some(dest) = new.and_then(|n| storage::moved_path(path, old, n)) {
                self.file.relink(dest.clone());
                self.remember(&dest);
            } else {
                self.detached = Some((
                    path.clone(),
                    self.file.saved.clone(),
                    self.doc.revision,
                    self.doc.dirty(),
                ));
                self.file.path = None;
                self.file.saved = None;
                self.file.recorded = 0;
                self.file.conflict = false;
                self.doc.unsaved();
            }
            if self.prefs.on("recovery")
                && let Err(err) = self.file.checkpoint(&self.doc)
            {
                self.notify(err.to_string());
            }
            self.media.clear();
            self.last_title.clear();
            self.layout_dirty = true;
        }
        if let Some((_, Some(path))) = &mut self.last_export
            && path.starts_with(old)
        {
            if let Some(p) = new.and_then(|n| storage::moved_path(path, old, n)) {
                *path = p
            } else {
                self.last_export = None
            }
        }
        if let Some(Pending::Open(path)) = &mut self.pending
            && path.starts_with(old)
        {
            if let Some(p) = new.and_then(|n| storage::moved_path(path, old, n)) {
                *path = p
            } else {
                self.pending = None;
                self.jump_after = None;
            }
        }
        if let Some((path, _)) = &mut self.jump_after
            && let Some(p) = new.and_then(|n| storage::moved_path(path, old, n))
        {
            *path = p
        }
        self.menu_state = 0;
        self.side.refresh = true
    }
    pub(super) fn path_changed(
        &mut self,
        old: &Path,
        new: Option<&Path>,
        w: &Window,
        cx: &mut Context<Self>,
    ) {
        if !self.test {
            storage::update_recents(old, new)
        }
        cx.global_mut::<Runtime>().closed.retain_mut(|p| {
            if !p.starts_with(old) {
                return true;
            }
            if let Some(path) = new.and_then(|n| storage::moved_path(p, old, n)) {
                *p = path;
                true
            } else {
                false
            }
        });
        self.update_paths(old, new);
        let own = w.window_handle().window_id();
        let old = old.to_owned();
        let new = new.map(Path::to_owned);
        cx.defer(move |app| {
            for h in app
                .windows()
                .into_iter()
                .filter(|h| h.window_id() != own)
                .filter_map(|h| h.downcast::<Editor>())
            {
                let _ = h.update(app, |ed, _, cx| {
                    ed.update_paths(&old, new.as_deref());
                    cx.notify()
                });
            }
        });
        cx.notify()
    }
    pub fn relocate(&mut self, old: &Path, new: &Path, w: &mut Window, cx: &mut Context<Self>) {
        if old == new {
            return;
        }
        if let Some(owner) = Self::other_document(old, w, cx) {
            let (old, new) = (old.to_owned(), new.to_owned());
            cx.defer(move |app| {
                let _ = owner.update(app, |ed, w, cx| {
                    w.activate_window();
                    ed.relocate(&old, &new, w, cx)
                });
            });
            return;
        }
        if self.file.path.as_deref() == Some(old) && self.file.external() {
            self.check_conflict();
            return;
        }
        if Self::other_document(&storage::canonical(new), w, cx).is_some() {
            self.notify(self.tr("Already open in another window", "另一窗口已打开此文稿"));
            return;
        }
        if self.file.path.as_deref() == Some(old)
            && !self.doc.readonly
            && !new.exists()
            && self.offer_doc_move(old, new)
        {
            cx.notify();
            return;
        }
        match storage::move_new(old, new) {
            Ok(()) => {
                let next = storage::canonical(new);
                self.record_move(old, &next, None, &[], cx);
                self.path_changed(old, Some(&next), w, cx)
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                self.notify(self.tr("This name is already in use.", "名称已被占用。"))
            }
            Err(e) => self.notify(e.to_string()),
        }
    }
    pub(super) fn poll_jobs(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let mut i = 0;
        while i < self.jobs.len() {
            let Some(value) = mac::take(self.jobs[i].id) else {
                i += 1;
                continue;
            };
            let job = self.jobs.remove(i);
            cx.notify();
            if job.action.starts_with("update-") {
                self.finish_update_job(job, value, w, cx);
                continue;
            }
            if value["cancel"].as_bool() == Some(true) {
                if job.action == "save" {
                    self.cancel_pending(cx)
                }
                continue;
            }
            if let Some(e) = value["error"].as_str() {
                self.notify(e);
                if job.action == "save" {
                    self.cancel_pending(cx)
                }
                continue;
            }
            let path = value["path"].as_str().map(PathBuf::from);
            match job.action.as_str() {
                "launch-folder" => {
                    if let Some(folder) = path.filter(|p| p.is_dir()) {
                        self.prefs.set("launchFolder", folder.to_string_lossy());
                        self.prefs.set("launch", "Custom");
                        self.apply_prefs(w, cx)
                    }
                }
                "pick-contact" => self.finish_contact(job, &value, w, cx),
                key if key.starts_with("side-copy-picker:")
                    || key.starts_with("side-move-picker:") =>
                {
                    if let Some(folder) = path
                        && let Some((how, old)) = key.split_once(':')
                    {
                        self.transfer_entry(
                            Path::new(old),
                            &folder,
                            how == "side-copy-picker",
                            w,
                            cx,
                        );
                    }
                }
                "save" => {
                    if let Some(p) = path {
                        self.save_to(&p, false, w, cx)
                    }
                }
                "utf8-copy" => {
                    if let Some(p) = path {
                        if self.file.path.as_ref() == Some(&storage::canonical(&p)) {
                            self.notify(
                                self.tr("Choose a different output file", "请选择不同的目标文件"),
                            );
                            continue;
                        }
                        if let Err(e) = storage::atomic_write(&p, self.doc.source().as_bytes()) {
                            self.notify(e.to_string())
                        } else {
                            self.new_window(Start::Path(p), false, w, cx)
                        }
                    }
                }
                "move" => {
                    if let (Some(old), Some(new)) = (self.file.path.clone(), path) {
                        self.relocate(&old, &new, w, cx)
                    }
                }
                "open" | "folder" | "image-local" | "import" => {
                    let Some(paths) = value["paths"].as_array() else {
                        continue;
                    };
                    if job.action == "image-local" {
                        let selected: Vec<_> = paths
                            .iter()
                            .filter_map(Value::as_str)
                            .map(PathBuf::from)
                            .collect();
                        if selected.iter().all(|p| Self::image_file(p)) {
                            if job.rev == self.doc.index.generation && job.selection == self.doc.sel
                            {
                                self.insert_images(&selected, w, cx);
                            }
                            continue;
                        }
                    }
                    for (index, p) in paths
                        .iter()
                        .filter_map(Value::as_str)
                        .map(PathBuf::from)
                        .enumerate()
                    {
                        match job.action.as_str() {
                            "import" => self.import_file(p, w, cx),
                            "image-local" => self.insert_file(&p, w, cx),
                            _ if index == 0 && p.is_dir() && !self.settings => {
                                self.open_path(p, w, cx)
                            }
                            _ if index > 0
                                || self.file.path.is_some()
                                || self.doc.dirty() && p.is_file() =>
                            {
                                self.new_window(Start::Path(p), false, w, cx)
                            }
                            _ => self.open_path(p, w, cx),
                        }
                    }
                }
                _ => self.transfer_result(job, value, w, cx),
            }
        }
    }
}

pub(super) struct RetryOpen {
    path: PathBuf,
    preserve: bool,
    encoding: Option<String>,
}
impl Editor {
    pub(super) fn open_failed(
        &mut self,
        path: &Path,
        preserve: bool,
        encoding: Option<&str>,
        error: &std::io::Error,
    ) {
        use std::io::ErrorKind;
        let description = match error.kind() {
            ErrorKind::NotFound => self
                .tr(
                    "The file or folder does not exist.",
                    "目标文件或文件夹不存在。",
                )
                .to_owned(),
            ErrorKind::PermissionDenied => self
                .tr(
                    "Check that you have permission to open this item.",
                    "请检查此文件或文件夹的访问权限。",
                )
                .to_owned(),
            ErrorKind::InvalidData => self
                .tr(
                    "The file cannot be decoded with this encoding.",
                    "无法使用此编码读取文件。",
                )
                .to_owned(),
            _ => error.to_string(),
        };
        let body = format!("{description}\n{}", path.display());
        self.prompt(
            "open-failed",
            self.tr("Open Failed", "无法打开"),
            &body,
            &[],
            self.tr("Try Again", "重试"),
            self.tr("Open…", "打开…"),
        );
        self.overlay.dialog.as_mut().unwrap().retry = Some(RetryOpen {
            path: path.to_owned(),
            preserve,
            encoding: encoding.map(str::to_owned),
        });
    }
    pub(super) fn retry_open(
        &mut self,
        request: RetryOpen,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if request.preserve && self.file.path.as_deref() == Some(request.path.as_path()) {
            self.pending = Some(Pending::Encoding(
                request.encoding.unwrap_or_else(|| "Auto".into()),
            ));
            self.approve_transition(w, cx);
        } else {
            self.open_path(request.path, w, cx)
        }
    }
}
