use super::*;
use std::path::Component;

pub(super) struct DocMove {
    source: PathBuf,
    target: PathBuf,
    rev: u64,
    assets: Option<(PathBuf, PathBuf)>,
    edits: Vec<(Range<usize>, String)>,
}

/// Only offer an entire folder move for a private per-document directory.
/// Absolute/shared folders, parent references and symbolic links stay in place.
fn bound_folder(source: &Path, target: &Path, pattern: &str) -> Option<(PathBuf, PathBuf)> {
    if !pattern.contains("${filename}") {
        return None;
    }
    let folder = |doc: &Path| -> Option<PathBuf> {
        let leaf = doc.file_stem()?.to_str()?;
        let mut path = doc.parent()?.to_path_buf();
        for part in Path::new(&pattern.replace("${filename}", leaf)).components() {
            match part {
                Component::CurDir => continue,
                Component::Normal(name) => path.push(name),
                _ => return None,
            }
            if path.is_symlink() {
                return None;
            }
        }
        (path != doc.parent()?).then_some(path)
    };
    let old = folder(source)?;
    let new = folder(target)?;
    if !old.is_dir()
        || new.exists()
        || new.starts_with(&old)
        || !new.parent()?.is_dir()
        || target.starts_with(&old)
    {
        return None;
    }
    Some((old, new))
}

fn reference_url(original: &str, target: &Path, base: &Path, html: bool) -> String {
    let mut result = storage::relative(target, base)
        .replace('%', "%25")
        .replace('#', "%23")
        .replace('?', "%3F")
        .replace('(', "%28")
        .replace(')', "%29")
        .replace('<', "%3C")
        .replace('>', "%3E");
    let suffix = original.find(['?', '#']).map_or("", |n| &original[n..]);
    if original.starts_with("./") && !result.starts_with('.') {
        result.insert_str(0, "./")
    }
    if !html || original.contains("%20") {
        result = result.replace(' ', "%20")
    }
    result.push_str(suffix);
    if html {
        crate::export::escape(&result)
    } else {
        result
    }
}

impl Editor {
    pub(super) fn offer_doc_move(&mut self, source: &Path, target: &Path) -> bool {
        let Some(base) = target.parent() else {
            return false;
        };
        let rule = self.copy_rule();
        let mut assets = bound_folder(
            source,
            target,
            rule.as_deref()
                .unwrap_or_else(|| self.prefs.image_template()),
        );
        let mut used = false;
        let mut edits = Vec::new();
        let mut seen = HashSet::new();
        let mut add = |pos: Range<usize>, url: &str, html: bool| {
            if !seen.insert(pos.clone())
                || url.starts_with(['/', '#', '?'])
                || url.starts_with("~/")
                || url::Url::parse(url).is_ok()
            {
                return;
            }
            let Some(file) = storage::local_path(url, Some(source), None) else {
                return;
            };
            let file = storage::canonical(&file);
            let moved = assets
                .as_ref()
                .and_then(|(a, b)| storage::moved_path(&file, a, b));
            let new_file = if let Some(moved) = moved {
                used = true;
                moved
            } else if source == file {
                target.to_owned()
            } else if source.parent() != target.parent() && file.exists() {
                file
            } else {
                return;
            };
            let new = reference_url(url, &new_file, base, html);
            if new != self.doc.slice(pos.clone()) {
                edits.push((pos, new))
            }
        };
        for line in &self.doc.index.lines {
            if line.kind.fenced() || line.kind == Kind::Meta {
                continue;
            }
            for mark in &line.marks {
                if mark.flags & markdown::LINK == 0 {
                    continue;
                }
                let raw = &line.raw[mark.outer.clone()];
                if !raw.starts_with('<')
                    && let Some(range) = self.doc.index.link_target(
                        raw,
                        line.start + mark.outer.start,
                        &line.raw[mark.inner.clone()],
                        &mark.value,
                    )
                {
                    add(range, &mark.value, false)
                }
            }
            for (start, _) in line.raw.match_indices('<') {
                if line.marks.iter().any(|m| {
                    m.flags & (markdown::INLINE_CODE | markdown::COMMENT) != 0
                        && m.outer.contains(&start)
                }) {
                    continue;
                }
                let Some(len) = line.raw[start..].find('>') else {
                    continue;
                };
                let tag = &line.raw[start..=start + len];
                let Some((name, _)) = tag.split_once(char::is_whitespace) else {
                    continue;
                };
                let key = match name.to_ascii_lowercase().as_str() {
                    "<a" => "href",
                    "<img" | "<audio" | "<video" | "<source" => "src",
                    _ => continue,
                };
                if let Some(src) = markdown::attr(tag, key) {
                    let at = line.start + (src.as_ptr() as usize - line.raw.as_ptr() as usize);
                    add(at..at + src.len(), &markdown::decode_attr(src), true);
                }
            }
        }
        if !used {
            assets = None
        }
        if edits.is_empty() && assets.is_none() {
            return false;
        }
        let message = if let Some((old, new)) = &assets {
            format!(
                "{} → {}\n{}",
                storage::name(old),
                storage::name(new),
                self.tr(
                    "Move this folder with the document and update its links?",
                    "随文稿一起移动此文件夹并更新文稿中的链接？"
                )
            )
        } else {
            self.tr(
                "Update relative links to keep local files accessible?",
                "要更新相对链接，以便继续访问原来的本地文件吗？",
            )
            .into()
        };
        self.prompt(
            "relocate-document",
            self.tr("Move Document", "移动文稿"),
            &message,
            &[],
            self.tr("Update Links", "更新链接"),
            self.tr("Document Only", "仅移动文稿"),
        );
        self.overlay.relocation = Some(DocMove {
            source: source.to_owned(),
            target: target.to_owned(),
            rev: self.doc.revision,
            assets,
            edits,
        });
        true
    }

    pub(super) fn apply_doc_move(
        &mut self,
        action: DocMove,
        update: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let DocMove {
            source,
            target,
            rev,
            assets,
            edits,
        } = action;
        if self.file.path.as_ref() != Some(&source)
            || self.doc.revision != rev
            || self.doc.marked.is_some()
            || self.file.external()
            || self.doc.readonly
        {
            self.notify(self.tr("The document changed. Try again.", "文稿已更改，请重试。"));
            return;
        }
        let moved = assets.filter(|_| update);
        if let Some((a, b)) = &moved
            && let Err(e) = storage::move_new(a, b)
        {
            self.notify(e.to_string());
            return;
        }
        if let Err(e) = storage::move_new(&source, &target) {
            if let Some((a, b)) = &moved
                && let Err(rollback) = storage::move_new(b, a)
            {
                self.notify(format!("{e}\n{}  {rollback}", b.display()));
                return;
            }
            self.notify(e.to_string());
            return;
        }
        self.record_move(
            &source,
            &storage::canonical(&target),
            moved.clone(),
            if update { &edits } else { &[] },
            cx,
        );
        if let Some((a, b)) = moved {
            self.path_changed(&a, Some(&b), w, cx)
        }
        if update {
            self.replace_images(edits, w, cx);
        }
        self.path_changed(&source, Some(&storage::canonical(&target)), w, cx);
    }
}

/// One file operation is shared by the sidebar menus in all windows.
/// Source edits have their own undo history and are reversed only when the
/// same URL bytes are still present at the recorded positions.
#[derive(Clone)]
pub(super) struct FileUndo {
    old: PathBuf,
    now: PathBuf,
    stamp: Option<storage::Stamp>,
    folder: Option<(PathBuf, PathBuf, Option<storage::Stamp>)>,
    references: Vec<(Range<usize>, String, String)>,
}
impl Editor {
    pub fn did_trash(
        &mut self,
        source: &Path,
        target: Option<&Path>,
        w: &Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(target) = target {
            self.record_move(source, target, None, &[], cx)
        } else {
            cx.global_mut::<Runtime>().last_file_change = None
        }
        self.path_changed(source, None, w, cx)
    }
    pub(super) fn record_move(
        &self,
        old: &Path,
        now: &Path,
        folder: Option<(PathBuf, PathBuf)>,
        changes: &[(Range<usize>, String)],
        cx: &mut Context<Self>,
    ) {
        let mut changes = changes.iter().collect::<Vec<_>>();
        changes.sort_by_key(|entry| entry.0.start);
        let mut delta = 0;
        let references = changes
            .into_iter()
            .map(|(range, text)| {
                let offset = range.start.saturating_add_signed(delta);
                delta += text.len() as isize - range.len() as isize;
                (
                    offset..offset + text.len(),
                    text.clone(),
                    self.doc.slice(range.clone()),
                )
            })
            .collect();
        cx.global_mut::<Runtime>().last_file_change = Some(FileUndo {
            old: old.to_owned(),
            now: now.to_owned(),
            stamp: storage::stamp(now),
            folder: folder.map(|(a, b)| {
                let stamp = storage::stamp(&b);
                (a, b, stamp)
            }),
            references,
        });
    }
    pub(super) fn undo_file(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(last) = cx.global::<Runtime>().last_file_change.clone() else {
            return;
        };
        if !last.references.is_empty() && self.file.path.as_ref() != Some(&last.now) {
            if let Some(win) = Self::other_document(&last.now, w, cx) {
                cx.defer(move |app| {
                    let _ = win.update(app, |ed, w, cx| {
                        w.activate_window();
                        ed.undo_file(w, cx);
                    });
                })
            } else {
                self.notify(self.tr(
                    "Open the moved document to restore its links.",
                    "请先打开移动后的文稿以恢复链接。",
                ))
            }
            return;
        }
        if last.old.exists() || Self::other_document(&last.old, w, cx).is_some() {
            self.notify(self.tr(
                "The original path is already in use.",
                "原路径已被占用，无法撤销。",
            ));
            return;
        }
        let current = self.file.path.as_ref() == Some(&last.now);
        if (current && self.file.external())
            || (!current && (last.stamp.is_none() || last.stamp != storage::stamp(&last.now)))
            || last
                .folder
                .as_ref()
                .is_some_and(|(a, b, id)| a.exists() || id.is_none() || storage::stamp(b) != *id)
            || (!last.references.is_empty()
                && (self.doc.readonly
                    || self.doc.marked.is_some()
                    || last
                        .references
                        .iter()
                        .any(|(at, s, _)| self.doc.slice(at.clone()) != *s)))
        {
            self.notify(self.tr(
                "The file or its links changed. Cannot undo the move.",
                "文件或链接已经改变，无法撤销移动。",
            ));
            return;
        }
        if let Some((old, new, _)) = &last.folder
            && let Err(e) = storage::move_new(new, old)
        {
            self.notify(e.to_string());
            return;
        }
        if let Err(e) = storage::move_new(&last.now, &last.old) {
            if let Some((old, new, _)) = &last.folder
                && let Err(e) = storage::move_new(old, new)
            {
                self.notify(format!("{}  {e}", old.display()));
                return;
            }
            self.notify(e.to_string());
            return;
        }
        cx.global_mut::<Runtime>().last_file_change = None;
        if let Some((a, b, _)) = &last.folder {
            self.path_changed(b, Some(a), w, cx)
        }
        if !last.references.is_empty() {
            let edits = last
                .references
                .into_iter()
                .map(|(pos, _, text)| (pos, text))
                .collect();
            self.replace_images(edits, w, cx)
        }
        self.path_changed(&last.now, Some(&last.old), w, cx);
        self.notify(self.tr("File operation undone", "已撤销文件操作"))
    }
}
