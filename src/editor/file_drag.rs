//! gpui-fast hands an outbound drag to AppKit only when it leaves the window.
use super::*;
use gpui::{ExternalDragPayload, FileDragPaths};

#[derive(Clone)]
pub(super) struct DraggedFile {
    path: PathBuf,
    directory: bool,
}
struct FilePreview {
    label: String,
    offset: Point<Pixels>,
}
impl Render for FilePreview {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .relative()
            .left(self.offset.x + px(8.))
            .top(self.offset.y + px(9.))
            .rounded(px(6.))
            .bg(gpui::rgba(0x2269c2dc))
            .text_color(gpui::white())
            .text_size(px(12.))
            .px(px(9.))
            .py(px(5.))
            .child(self.label.clone())
    }
}
impl Editor {
    pub(super) fn draggable_rows(&self) -> Vec<gpui::AnyElement> {
        if !self.side.open
            || self.plain_compare.is_some()
            || self.settings
            || self.overlay.dialog.is_some()
            || self.overlay.popup.is_some()
            || self.overlay.quick
            || !matches!(self.side.kind, SideKind::Articles | SideKind::Files)
        {
            return vec![];
        }
        self.hits
            .iter()
            .filter_map(|hit| {
                let index = hit.id.strip_prefix("side:")?.parse::<usize>().ok()?;
                let item = self.side.items.get(index)?;
                let path = item.path.as_ref()?.clone();
                let r = hit.r;
                let left = if item.dir {
                    26. + item.depth as f32 * 14.
                } else {
                    r.x
                };
                if r.right() <= left || r.h <= 1. {
                    return None;
                }
                let payload = DraggedFile {
                    path,
                    directory: item.dir,
                };
                Some(
                    div()
                        .id(("tree-row", index))
                        .absolute()
                        .left(px(left))
                        .top(px(r.y))
                        .w(px(r.right() - left))
                        .h(px(r.h))
                        .on_drag(payload, |file, pos, _, app| {
                            app.new(|_| FilePreview {
                                label: storage::name(&file.path),
                                offset: pos,
                            })
                        })
                        .external_drag_payload(|file: &DraggedFile, _, _| {
                            Some(ExternalDragPayload::Files(FileDragPaths::new([(
                                file.path.clone(),
                                file.directory,
                            )])))
                        })
                        .into_any_element(),
                )
            })
            .collect()
    }
    fn drop_folder(&self, point: Point<Pixels>) -> Option<PathBuf> {
        if !self.side.open
            || self.side.kind != SideKind::Files
            || self.overlay.dialog.is_some()
            || self.overlay.quick
        {
            return None;
        }
        let (x, y) = (f32::from(point.x), f32::from(point.y));
        if x > self.side.width
            || x < 0.
            || y < self.side.area.y - 27.
            || y > self.side.area.bottom()
        {
            return None;
        }
        let id = self.hit_id(x, y);
        let item = id
            .strip_prefix("side:")
            .or_else(|| id.strip_prefix("fold:"))
            .and_then(|n| n.parse::<usize>().ok())
            .and_then(|i| self.side.items.get(i));
        if let Some(item) = item
            && let Some(path) = &item.path
        {
            if item.dir {
                return Some(path.clone());
            }
            return path.parent().map(Path::to_owned);
        }
        self.file.folder.clone()
    }
    pub(super) fn duplicate_sidebar_file(&mut self) {
        let Some(source) = self.context_path.clone() else {
            return;
        };
        let suffix = self.tr("copy", "副本");
        let (stem, ext) = if source.is_dir() {
            (storage::name(&source), String::new())
        } else {
            (
                source
                    .file_stem()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_string(),
                source
                    .extension()
                    .map_or(String::new(), |ext| format!(".{}", ext.to_string_lossy())),
            )
        };
        for n in 1..10000 {
            let number = if n == 1 {
                String::new()
            } else {
                format!(" {n}")
            };
            let target = source.with_file_name(format!("{stem} {suffix}{number}{ext}"));
            if !target.exists() {
                self.copy_entry(&source, &target);
                return;
            }
        }
        self.notify(self.tr("No available file name", "没有可用的文件名"));
    }
    fn copy_entry(&mut self, source: &Path, dest: &Path) {
        let result = mac::call("copy-exclusive", json!({"path":source,"dest":dest}));
        if result != true {
            self.notify(
                result
                    .as_str()
                    .unwrap_or(self.tr("Copy failed", "复制失败")),
            );
        } else {
            self.side.refresh = true;
            if let Some(parent) = dest.parent() {
                self.side.expanded.insert(parent.to_owned());
            }
        }
    }
    pub(super) fn transfer_entry(
        &mut self,
        source: &Path,
        folder: &Path,
        copy: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(name) = source.file_name() else {
            return;
        };
        let dest = folder.join(name);
        if dest == source {
            return;
        }
        if !folder.is_dir() || storage::canonical(folder).starts_with(storage::canonical(source)) {
            self.notify(self.tr("Choose a different destination", "请选择其他目标位置"));
            return;
        }
        if copy {
            self.copy_entry(source, &dest);
        } else {
            self.side.expanded.insert(folder.to_owned());
            self.relocate(source, &dest, w, cx)
        }
    }
    pub(super) fn drop_external_in_tree(
        &mut self,
        items: &ExternalPaths,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(folder) = self.drop_folder(w.mouse_position()) else {
            return false;
        };
        for path in &items.0 {
            self.transfer_entry(path, &folder, true, w, cx)
        }
        cx.notify();
        true
    }
    pub(super) fn drop_sidebar_file(
        &mut self,
        file: &DraggedFile,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.plain_compare.is_some() {
            return;
        }
        self.drag = None;
        self.field = None;
        let point = w.mouse_position();
        let (x, y) = (point.x.into(), point.y.into());
        if let Some(folder) = self.drop_folder(point) {
            self.transfer_entry(&file.path, &folder, w.modifiers().alt, w, cx)
        } else if self.view.contains(x, y)
            && self.overlay.dialog.is_none()
            && !self.overlay.quick
            && !self.doc.readonly
        {
            self.doc.to(self.mouse_offset(x, y), false);
            self.insert_file(&file.path, w, cx)
        }
        cx.notify()
    }
}

impl Editor {
    /// Map keyboard commands to the selected filesystem row, never the active
    /// document or the row left behind by an earlier context menu.
    pub(super) fn tree_clipboard_key(
        &mut self,
        id: &str,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.file_list_focused()
            || !matches!(
                id,
                "copy"
                    | "paste"
                    | "copy-path"
                    | "duplicate"
                    | "rename"
                    | "reveal"
                    | "erase-start"
                    | "undo"
            )
        {
            return false;
        }
        if id == "undo" {
            self.command("side-undo", w, cx);
            return true;
        }
        let path = self
            .side
            .index
            .and_then(|i| self.side.items.get(i))
            .and_then(|item| item.path.clone());
        if path.is_none() && id != "paste" {
            return true;
        }
        self.context_path = path.or_else(|| self.file.folder.clone());
        self.command(
            match id {
                "copy" => "side-copy-file",
                "paste" => "side-paste-files",
                "copy-path" => "side-copy",
                "rename" => "side-rename",
                "duplicate" => "side-duplicate",
                "reveal" => "side-reveal",
                "erase-start" => "side-trash",
                _ => unreachable!(),
            },
            w,
            cx,
        );
        true
    }
    pub(super) fn copy_tree_item(&mut self) {
        if let Some(source) = self.context_path.as_ref()
            && mac::call("copy-file-list", json!({"paths":[source]})) != true
        {
            self.notify(self.tr("Could not copy this item", "无法复制这个项目"));
        }
    }
    pub(super) fn paste_tree_items(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(folder) = self
            .context_path
            .as_deref()
            .and_then(|path| {
                if path.is_dir() {
                    Some(path)
                } else {
                    path.parent()
                }
            })
            .map(Path::to_owned)
        else {
            return;
        };
        let items = mac::call("paste-file-list", json!({}));
        let mut seen = HashSet::new();
        for path in items
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            let source = PathBuf::from(path);
            if !source.is_absolute() || !seen.insert(source.clone()) {
                continue;
            }
            if source.parent() == Some(&folder) {
                let target = self.context_path.replace(source);
                self.duplicate_sidebar_file();
                self.context_path = target;
            } else {
                self.transfer_entry(&source, &folder, true, w, cx);
            }
        }
    }

    pub(super) fn tree_destinations(&self, copy: bool) -> Vec<Choice> {
        let Some(source) = self.context_path.as_deref() else {
            return vec![];
        };
        let prefix = if copy { "side-copy-to" } else { "side-move-to" };
        let parent = source.parent();
        let mut folders = Vec::new();
        let mut visited = HashSet::new();
        let choices = self
            .file
            .folder
            .iter()
            .cloned()
            .chain(
                self.side
                    .items
                    .iter()
                    .filter(|it| it.dir)
                    .filter_map(|it| it.path.clone()),
            )
            .chain(storage::recent_and_pinned());
        for path in choices {
            if Some(path.as_path()) == parent
                || path.starts_with(source)
                || !visited.insert(path.clone())
                || !path.is_dir()
            {
                continue;
            }
            folders.push(path);
            if folders.len() >= 12 {
                break;
            }
        }
        let mut list = Vec::new();
        for path in &folders {
            let mut name = path.file_name().map(Path::new).unwrap_or(path);
            while folders
                .iter()
                .any(|other| other != path && other.ends_with(name))
            {
                let Some(parent) = path.ancestors().nth(name.components().count() + 1) else {
                    name = path;
                    break;
                };
                let Ok(candidate) = path.strip_prefix(parent) else {
                    break;
                };
                name = candidate;
            }
            let name = name.display();
            let title = if copy {
                format!("{} {name}", self.tr("Copy to", "复制到"))
            } else {
                format!("{} {name}", self.tr("Move to", "移动到"))
            };
            list.push(Choice::new(
                &format!("{prefix}:{}", path.display()),
                &title,
                "folder",
            ));
        }
        if !list.is_empty() {
            list.push(Choice::separator())
        }
        list.push(Choice::new(
            prefix,
            self.tr("Choose Folder…", "选取文件夹…"),
            "folder.badge.plus",
        ));
        list
    }
    pub(super) fn choose_tree_destination(&mut self, copy: bool, w: &Window) {
        if let Some(path) = self.context_path.as_ref() {
            let prefix = if copy {
                "side-copy-picker"
            } else {
                "side-move-picker"
            };
            self.spawn_job(
                w,
                &format!("{prefix}:{}", path.display()),
                "openPanel",
                json!({"folder":true,"dir":path.parent()}),
            );
        }
    }
}
