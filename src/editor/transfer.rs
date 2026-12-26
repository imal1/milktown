use super::*;
use crate::export;
use std::{fs, io::Write, process::Command as Process};

mod upload;

const COPY_KEY: &str = "typora-copy-images-to";
pub(super) struct ImageRequest {
    generation: u64,
    selection: Selection,
    destination: Option<PathBuf>,
    refs: Vec<ImageRef>,
}

fn pandoc(p: &Prefs) -> String {
    if !p.get("pandoc").is_empty() {
        return p.get("pandoc").into();
    }
    for s in [
        "/opt/homebrew/bin/pandoc",
        "/usr/local/bin/pandoc",
        "/usr/bin/pandoc",
    ] {
        if Path::new(s).is_file() {
            return s.into();
        }
    }
    "pandoc".into()
}
fn execute(process: &mut Process, stdin: Option<String>) -> Result<String, String> {
    use std::process::Stdio;
    process
        .stdin(if stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = process
        .spawn()
        .map_err(|e| format!("{}  {e}", process.get_program().to_string_lossy()))?;
    let writer = stdin.and_then(|data| {
        child
            .stdin
            .take()
            .map(|mut pipe| std::thread::spawn(move || pipe.write_all(data.as_bytes())))
    });
    let result = child.wait_with_output().map_err(|e| e.to_string())?;
    let written = writer.map(|handle| handle.join());
    if !result.status.success() {
        let msg: String = String::from_utf8_lossy(&result.stderr)
            .chars()
            .take(420)
            .collect();
        return Err(if msg.trim().is_empty() {
            result.status.to_string()
        } else {
            msg
        });
    }
    if let Some(status) = written {
        status
            .map_err(|_| "Input writer stopped".to_string())?
            .map_err(|e| e.to_string())?;
    }
    String::from_utf8(result.stdout).map_err(|e| e.to_string())
}
#[derive(Clone)]
struct ImageRef {
    url: String,
    alt: String,
    range: Range<usize>,
    pos: Range<usize>,
    html: bool,
}
impl ImageRef {
    fn remote(&self) -> bool {
        self.url.starts_with("https://") || self.url.starts_with("http://")
    }
}

/// Only one download is buffered at a time. Range edits for both local and
/// remote references are committed together after all downloads finish.
pub(super) struct ImageBatch {
    action: String,
    dest: PathBuf,
    generation: u64,
    document: Option<PathBuf>,
    refs: Vec<ImageRef>,
    staging: Option<upload::UploadFolder>,
    urls: VecDeque<String>,
    running: Option<u64>,
    downloaded: std::collections::HashMap<String, PathBuf>,
    errors: Vec<String>,
}
impl Drop for ImageBatch {
    fn drop(&mut self) {
        if let Some(id) = self.running.take() {
            mac::forget(id)
        }
    }
}
impl ImageBatch {
    fn start_next(&mut self) {
        if let Some(url) = self.urls.front() {
            self.running = Some(mac::start(None, "image", json!({"url":url,"store":true})));
        }
    }
    fn local_name(&self, url: &str, ext: &str) -> PathBuf {
        // Parse only the last segment. A URL must not select a folder or an
        // executable extension, even if it contains encoded path separators.
        let raw = url::Url::parse(url).ok().and_then(|u| {
            let name = u.path_segments()?.next_back()?;
            url::Url::parse(&format!("file:///{name}"))
                .ok()?
                .to_file_path()
                .ok()
        });
        let base = raw
            .as_deref()
            .and_then(Path::file_stem)
            .and_then(|s| s.to_str())
            .map(|s| s.trim_start_matches('.').trim())
            .filter(|s| {
                !s.is_empty()
                    && s.len() <= 180
                    && !s.contains([':', '\\'])
                    && !s.chars().any(char::is_control)
            })
            .unwrap_or("image");
        storage::unique_path(&self.dest, base, ext)
    }
}
impl Editor {
    pub(super) fn image_file(path: &Path) -> bool {
        matches!(
            path.extension()
                .and_then(|e| e.to_str())
                .unwrap_or_default()
                .to_ascii_lowercase()
                .as_str(),
            "jpeg"
                | "jpg"
                | "jpe"
                | "png"
                | "gif"
                | "bmp"
                | "tif"
                | "tiff"
                | "svg"
                | "webp"
                | "avif"
                | "heic"
                | "heif"
                | "ico"
                | "icns"
        )
    }
    pub(super) fn copy_rule(&self) -> Option<String> {
        if self.doc.index.lines[0].kind != Kind::Meta {
            return None;
        }
        storage::image_option(
            self.doc.index.lines.iter().map(|l| l.raw.as_str()),
            COPY_KEY,
        )
    }
    fn expand_image_dir(&self, template: &str) -> PathBuf {
        let doc = self.file.path.as_ref();
        let name = doc
            .and_then(|p| p.file_stem())
            .and_then(|s| s.to_str())
            .unwrap_or("Untitled");
        let base = doc
            .and_then(|p| p.parent())
            .or(self.file.folder.as_deref())
            .map(Path::to_path_buf)
            .unwrap_or_else(|| storage::root().join("Images"));
        let path = template.replace("${filename}", name);
        if let Some(p) = path.strip_prefix("~/") {
            return PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(p);
        }
        base.join(path)
    }
    fn inside_document(&self, folder: &Path) -> bool {
        let Some(base) = self.file.path.as_deref().and_then(Path::parent) else {
            return false;
        };
        let Ok(tail) = folder.strip_prefix(base) else {
            return false;
        };
        let mut dir = base.to_owned();
        for c in tail.components() {
            match c {
                std::path::Component::CurDir => continue,
                std::path::Component::Normal(name) => dir.push(name),
                _ => return false,
            }
            if dir.is_symlink() {
                return false;
            }
        }
        true
    }
    pub(super) fn image_dir(&self) -> PathBuf {
        if !self.replacing_metadata()
            && let Some(pattern) = self.copy_rule()
            && !matches!(pattern.as_str(), "ipic" | "upload")
        {
            let folder = self.expand_image_dir(&pattern);
            if self.prefs.on("yamlCopy") && self.inside_document(&folder) {
                return folder;
            }
        }
        self.expand_image_dir(self.prefs.image_template())
    }
    pub(super) fn accept_image_request(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(request) = self.overlay.image_request.take()
            && !self.doc.readonly
            && request.generation == self.doc.index.generation
            && request.selection == self.doc.sel
        {
            if let Some(dir) = request.destination {
                self.start_image_batch("image-copy", &dir, request.refs, w, cx)
            } else if request.refs.first().is_some_and(ImageRef::remote) {
                self.start_image_batch("image-rehost", Path::new(""), request.refs, w, cx)
            } else {
                self.upload_images(Some(request.refs), w, cx)
            }
        }
    }
    fn image_root(&self) -> Option<PathBuf> {
        storage::image_root(
            self.doc.index.lines.iter().map(|l| l.raw.as_str()),
            self.file.path.as_deref(),
        )
    }
    pub(super) fn image_path(&self, url: &str) -> Option<PathBuf> {
        storage::local_path(url, self.file.path.as_deref(), self.image_root().as_deref())
    }
    fn replacing_metadata(&self) -> bool {
        let selection = self.doc.sel.range();
        !selection.is_empty()
            && self
                .doc
                .index
                .lines
                .iter()
                .take_while(|l| l.kind == Kind::Meta)
                .any(|l| l.start < selection.end && selection.start < l.end())
    }
    fn file_url(&self, p: &Path, replacing: bool) -> String {
        let root = if replacing && self.replacing_metadata() {
            None
        } else {
            self.image_root()
        };
        let mut s = if let Some(root) = root
            && let Ok(tail) = storage::canonical(p).strip_prefix(root)
        {
            format!("/{}", tail.to_string_lossy())
        } else if self.prefs.on("relative")
            && let Some(dir) = self.file.path.as_ref().and_then(|p| p.parent())
        {
            storage::relative(p, dir)
        } else {
            p.to_string_lossy().into_owned()
        };
        if self.prefs.on("dotSlash") && !s.starts_with(['.', '/']) {
            s.insert_str(0, "./")
        }
        s = s
            .replace('%', "%25")
            .replace('\n', "%0A")
            .replace('\r', "%0D")
            .replace('\t', "%09")
            .replace('\\', "%5C")
            .replace('"', "%22")
            .replace('#', "%23")
            .replace('?', "%3F")
            .replace('(', "%28")
            .replace(')', "%29")
            .replace('<', "%3C")
            .replace('>', "%3E");
        if self.prefs.on("encodeImage") {
            s.replace(' ', "%20")
        } else if s.contains(' ') {
            format!("<{s}>")
        } else {
            s
        }
    }
    fn copy_local(path: &Path, folder: &Path) -> std::io::Result<PathBuf> {
        fs::create_dir_all(folder)?;
        if path
            .parent()
            .is_some_and(|p| storage::canonical(p) == storage::canonical(folder))
        {
            return Ok(path.to_owned());
        }
        let name = path.file_stem().and_then(|s| s.to_str()).unwrap_or("image");
        let extension = path.extension().and_then(|e| e.to_str()).unwrap_or("png");
        let target = storage::unique_path(folder, name, extension);
        let mut input = fs::File::open(path)?;
        let mut file = fs::File::create_new(&target)?;
        if let Err(error) = std::io::copy(&mut input, &mut file).and_then(|_| file.sync_all()) {
            drop(file);
            let _ = fs::remove_file(&target);
            return Err(error);
        }
        Ok(target)
    }
    fn image_refs(&self, all: bool) -> Vec<ImageRef> {
        let mut out = Vec::new();
        let current = self.doc.line(self.doc.cursor());
        let lines = &self.doc.index.lines;
        let lines = if all {
            &lines[..]
        } else {
            &lines[current..=current]
        };
        for line in lines {
            if line.kind.fenced() {
                continue;
            }
            for mark in &line.marks {
                if mark.flags & markdown::IMAGE == 0 || mark.value.is_empty() {
                    continue;
                }
                let raw = &line.raw[mark.outer.clone()];
                if raw.starts_with('<') {
                    continue;
                }
                let start = line.start + mark.outer.start;
                let Some(pos) = self.doc.index.link_target(
                    raw,
                    start,
                    &line.raw[mark.inner.clone()],
                    &mark.value,
                ) else {
                    continue;
                };
                out.push(ImageRef {
                    url: mark.value.clone(),
                    alt: line.raw[mark.inner.clone()].to_owned(),
                    range: start..start + raw.len(),
                    pos,
                    html: false,
                });
            }
            if !line.raw.contains('<') {
                continue;
            }
            let lower = line.raw.to_ascii_lowercase();
            for (start, _) in lower.match_indices("<img ") {
                let Some(end) = lower[start..].find('>').map(|n| start + n + 1) else {
                    continue;
                };
                if line
                    .marks
                    .iter()
                    .any(|m| m.flags & markdown::INLINE_CODE != 0 && m.outer.contains(&start))
                {
                    continue;
                }
                let raw = &line.raw[start..end];
                let Some(src) = markdown::attr(raw, "src") else {
                    continue;
                };
                let url = markdown::decode_attr(src);
                let at = line.start + (src.as_ptr() as usize - line.raw.as_ptr() as usize);
                let alt = markdown::attr(raw, "alt")
                    .map(markdown::decode_attr)
                    .unwrap_or_default();
                out.push(ImageRef {
                    url,
                    alt,
                    range: line.start + start..line.start + end,
                    pos: at..at + src.len(),
                    html: true,
                });
            }
        }
        if all {
            let mut targets = std::collections::HashSet::new();
            out.retain(|item| targets.insert(item.pos.clone()));
        } else if out.len() > 1 {
            out.sort_by_key(|item| {
                self.doc
                    .cursor()
                    .abs_diff(self.doc.cursor().clamp(item.range.start, item.range.end))
            });
            out.truncate(1)
        }
        out
    }
    fn updated_url(&self, reference: &ImageRef, target: &Path) -> String {
        let url = self.file_url(target, false);
        if reference.html {
            export::escape(url.trim_matches(['<', '>']))
        } else {
            url
        }
    }
    pub(super) fn camera_attachment(
        &mut self,
        ext: &str,
        valid: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // The OS can return a capture after the user switched documents.
        // Don't write it into a different document's image directory.
        if !valid || !matches!(ext, "pdf" | "png" | "jpg" | "heic") {
            mac::invoke(Some(w), "services-asset", json!({}));
            self.notify(self.tr(
                "The selection changed. Import the capture again.",
                "选区已更改，请重新导入。",
            ));
            return;
        }
        let dir = self.image_dir();
        if let Err(err) = fs::create_dir_all(&dir) {
            mac::invoke(Some(w), "services-asset", json!({}));
            self.notify(err.to_string());
            return;
        }
        let stem = if ext == "pdf" { "scan" } else { "image" };
        let path = storage::unique_path(&dir, &format!("{stem}-{}", storage::now()), ext);
        if mac::invoke(
            Some(w),
            "services-asset",
            json!({"path":path,"generation":self.service_generation}),
        ) == true
        {
            self.insert_file(&path, w, cx);
        } else {
            self.notify(self.tr("Couldn’t save the capture", "无法保存设备导入的文件"));
        }
    }
    pub fn insert_file(&mut self, path: &Path, w: &mut Window, cx: &mut Context<Self>) {
        if self.doc.readonly || self.settings {
            return;
        }
        if Self::image_file(path) {
            self.insert_images(&[path.to_path_buf()], w, cx);
            return;
        }
        if let Some(tag) = crate::player::Clip::file_type(path) {
            let src = export::escape(self.file_url(path, true).trim_matches(['<', '>']));
            let text = format!("<{tag} src=\"{src}\" controls></{tag}>");
            self.block(&text, text.len());
        } else {
            let alt = Self::image_label(path);
            self.doc
                .insert(&format!("[{alt}]({})", self.file_url(path, true)));
        }
        self.changed(true, w, cx)
    }
    fn image_label(path: &Path) -> String {
        storage::name(path)
            .replace('\\', "\\\\")
            .replace('[', "\\[")
            .replace(']', "\\]")
            .replace(['\n', '\r'], " ")
    }
    pub fn insert_images(&mut self, paths: &[PathBuf], w: &mut Window, cx: &mut Context<Self>) {
        if self.doc.readonly || self.settings || paths.is_empty() {
            return;
        }
        let apply = self.prefs.on("applyLocal");
        let rule = (apply && !self.replacing_metadata())
            .then(|| self.copy_rule())
            .flatten();
        let upload = if let Some(pattern) = &rule {
            matches!(pattern.as_str(), "ipic" | "upload")
        } else {
            apply && self.prefs.get("images") == "Upload"
        };
        let copy = if let Some(pattern) = &rule {
            (!upload).then(|| self.expand_image_dir(pattern))
        } else {
            (apply && self.prefs.image_copy_target().is_some()).then(|| self.image_dir())
        };
        let external = rule.is_some()
            && copy
                .as_deref()
                .is_some_and(|dir| !self.prefs.on("yamlCopy") || !self.inside_document(dir));
        let mut input = String::new();
        let start = self.doc.sel.range().start;
        let mut sites = HashSet::new();
        for path in paths {
            if !Self::image_file(path) {
                continue;
            }
            let path = if let Some(dir) = &copy
                && !external
            {
                match Self::copy_local(path, dir) {
                    Ok(p) => p,
                    Err(e) => {
                        self.notify(e.to_string());
                        continue;
                    }
                }
            } else {
                path.clone()
            };
            if !input.is_empty() {
                input.push_str(self.doc.eol);
                input.push_str(self.doc.eol);
            }
            let a = start + input.len();
            let alt = Self::image_label(&path);
            let url = self.file_url(&path, true);
            input.push_str(&format!("![{alt}]({url})"));
            sites.insert(a..start + input.len());
        }
        if input.is_empty() {
            return;
        }
        self.doc.insert(&input);
        self.changed(true, w, cx);
        if !external && !upload {
            return;
        }
        // A drop inside a code span might not create any image node. Never
        // fall back to uploading a neighbouring image already in the document.
        let refs: Vec<_> = self
            .image_refs(true)
            .into_iter()
            .filter(|r| sites.contains(&r.range))
            .collect();
        self.finish_image_insert(refs, copy, external, upload, w, cx)
    }
    pub(super) fn inserted_remote_images(
        &mut self,
        span: Range<usize>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.settings
            || self.modes.source
            || self.doc.readonly
            || !self.prefs.on("applyRemote")
            || !self.prefs.on("online")
            || span.is_empty()
        {
            return;
        }
        let rule = self.copy_rule();
        let upload = rule
            .as_deref()
            .map_or(self.prefs.get("images") == "Upload", |pattern| {
                matches!(pattern, "upload" | "ipic")
            });
        if !upload && rule.is_none() && self.prefs.image_copy_target().is_none() {
            return;
        }
        let refs: Vec<_> = self
            .image_refs(true)
            .into_iter()
            .filter(|image| {
                image.remote()
                    && span.start <= image.range.start
                    && image.range.end <= span.end
                    && span.start <= image.pos.start
                    && image.pos.end <= span.end
            })
            .collect();
        if refs.is_empty() {
            return;
        }
        let copy = (!upload).then(|| {
            rule.as_deref()
                .map_or_else(|| self.image_dir(), |pat| self.expand_image_dir(pat))
        });
        let external = rule.is_some()
            && copy
                .as_deref()
                .is_some_and(|dir| !self.prefs.on("yamlCopy") || !self.inside_document(dir));
        if !upload
            && !external
            && let Some(dir) = &copy
        {
            self.start_image_batch("image-copy", dir, refs, w, cx);
        } else {
            self.finish_image_insert(refs, copy, external, upload, w, cx);
        }
    }
    fn finish_image_insert(
        &mut self,
        refs: Vec<ImageRef>,
        copy: Option<PathBuf>,
        external: bool,
        upload: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if refs.is_empty() {
            return;
        }
        if external
            || upload && self.prefs.get("images") != "Upload" && !self.prefs.on("yamlUpload")
        {
            let (title, label) = if external {
                (
                    self.tr(
                        "Copy to the folder specified by this document?",
                        "复制到文稿指定的文件夹？",
                    ),
                    self.tr("Copy", "复制"),
                )
            } else {
                (
                    self.tr(
                        "This document requests image upload",
                        "这篇文稿请求上传图片",
                    ),
                    self.tr("Upload", "上传"),
                )
            };
            let detail = copy.as_ref().map_or_else(
                || self.prefs.get("imageService").to_owned(),
                |dir| dir.display().to_string(),
            );
            self.overlay.image_request = Some(ImageRequest {
                generation: self.doc.index.generation,
                selection: self.doc.sel,
                destination: copy,
                refs,
            });
            self.prompt("image-request", title, &detail, &[], label, "");
        } else if upload && refs.first().is_some_and(ImageRef::remote) {
            self.start_image_batch("image-rehost", Path::new(""), refs, w, cx)
        } else if upload {
            self.upload_images(Some(refs), w, cx)
        }
    }
    pub(super) fn image_html_mode(&self) -> Option<bool> {
        self.image_refs(false).first().map(|item| item.html)
    }
    fn image_html(&self, image: &ImageRef) -> String {
        if image.html {
            self.doc.slice(image.range.clone())
        } else {
            let mut raw = self.doc.slice(image.range.clone());
            if !image.range.contains(&image.pos.start) {
                raw.push_str("\n\n");
                raw.push_str(&self.doc.index.lines[self.doc.line(image.pos.start)].raw);
            }
            let mapped = markdown::punctuation::map_rules(
                &raw,
                self.prefs.on("strict"),
                self.prefs.on("remap"),
            );
            let title = pulldown_cmark::Parser::new(&mapped.text)
                .find_map(|e| match e {
                    pulldown_cmark::Event::Start(pulldown_cmark::Tag::Image { title, .. })
                        if !title.is_empty() =>
                    {
                        Some(format!(" title=\"{}\"", export::escape(&title)))
                    }
                    _ => None,
                })
                .unwrap_or_default();
            format!(
                "<img src=\"{}\" alt=\"{}\"{title} />",
                export::escape(&image.url),
                export::escape(&image.alt)
            )
        }
    }
    fn set_image_style(&mut self, css: &str) {
        let Some(image) = self.image_refs(false).pop() else {
            return;
        };
        let mut html = self.image_html(&image);
        if let Some(style) = markdown::attr(&html, "style") {
            let start = style.as_ptr() as usize - html.as_ptr() as usize;
            let mut kept = style
                .split(';')
                .filter(|s| {
                    !s.is_empty()
                        && !s.split_once(':').is_some_and(|(name, _)| {
                            ["zoom", "width", "height"]
                                .iter()
                                .any(|key| name.trim().eq_ignore_ascii_case(key))
                        })
                })
                .collect::<Vec<_>>();
            kept.push(css);
            let updated = kept.join(";");
            html.replace_range(start..start + style.len(), &updated)
        } else if let Some(end) = html.rfind('>') {
            let offset = html[..end]
                .trim_end()
                .trim_end_matches('/')
                .trim_end()
                .len();
            html.insert_str(offset, &format!(" style=\"{css}\""))
        }
        self.doc.replace(image.range, &html)
    }
    pub(super) fn scale_image(&mut self, percent: usize) {
        self.set_image_style(&format!("zoom:{}%", percent.clamp(1, 1000)))
    }
    pub(super) fn resize_image(&mut self, width: &str, height: &str) {
        let dim = |s: &str| {
            if let Ok(n) = s.trim_end_matches('%').parse::<usize>() {
                if s.ends_with('%') {
                    format!("{}%", n.clamp(1, 1000))
                } else {
                    format!("{}px", n.clamp(1, 16000))
                }
            } else {
                "auto".into()
            }
        };
        self.set_image_style(&format!("width:{};height:{}", dim(width), dim(height)))
    }
    pub(super) fn image_action(&mut self, id: &str, w: &mut Window, cx: &mut Context<Self>) {
        if self.doc.readonly && !matches!(id, "copy-file-image" | "image-open" | "image-open-file")
        {
            return;
        }
        let all = id.ends_with("all");
        let list = self.image_refs(all);
        let Some(first) = list.first() else {
            self.notify(self.tr("No image selected", "未选中图片"));
            return;
        };
        match id {
            "image-size" => self.prompt(
                id,
                self.tr("Image Size", "图片大小"),
                self.tr(
                    "Use pixels or a percentage. Leave blank for auto.",
                    "输入像素或百分比，留空时自动计算。",
                ),
                &[
                    (self.tr("Width", "宽度"), "50%"),
                    (self.tr("Height", "高度"), ""),
                ],
                self.tr("Apply", "应用"),
                "",
            ),
            "image-delete" => {
                self.doc.replace(first.range.clone(), "");
                self.changed(true, w, cx)
            }
            "image-open-file" => {
                if let Some(path) = self
                    .image_path(&first.url)
                    .filter(|p| p.is_file() && Self::image_file(p))
                {
                    mac::open(&path)
                } else {
                    self.open_link(&first.url, w, cx)
                }
            }
            "image-open" => {
                if let Some(path) = self.image_path(&first.url) {
                    mac::call("reveal", json!({"path":path}));
                } else {
                    self.open_link(&first.url, w, cx)
                }
            }
            "copy-file-image" if first.remote() => {
                if self.prefs.on("online") {
                    self.spawn_job(
                        w,
                        "copy-render",
                        "image",
                        json!({"url":first.url,"kind":"copy-image"}),
                    );
                } else {
                    self.notify(self.tr("Remote images disabled", "已关闭加载网络图片"));
                }
            }
            "copy-file-image" | "image-rename" | "image-trash" => {
                let Some(path) = self
                    .image_path(&first.url)
                    .filter(|p| p.is_file() && Self::image_file(p))
                else {
                    self.notify(self.tr("Select a local image", "请选择本地图片"));
                    return;
                };
                if id == "image-rename" {
                    self.spawn_job(
                        w,
                        id,
                        "savePanel",
                        json!({"name":storage::name(&path),"dir":path.parent()}),
                    )
                } else if id == "image-trash" {
                    self.prompt(
                        id,
                        self.tr("Move image to Trash?", "将图片文件移到废纸篓？"),
                        &path.to_string_lossy(),
                        &[],
                        self.tr("Move to Trash", "移到废纸篓"),
                        "",
                    )
                } else if mac::call("copy-file-image", json!({"path":path})).as_bool() != Some(true)
                {
                    self.notify(self.tr("Could not copy this image", "无法复制图片"))
                }
            }
            "image-syntax" | "image-markdown" | "image-html" => {
                if (id == "image-html" && first.html) || (id == "image-markdown" && !first.html) {
                    return;
                }
                let syntax = if first.html {
                    let raw = self.doc.slice(first.range.clone());
                    let title = markdown::attr(&raw, "title")
                        .map(markdown::decode_attr)
                        .filter(|s| !s.is_empty())
                        .map(|s| format!(" \"{}\"", s.replace('\\', "\\\\").replace('"', "\\\"")))
                        .unwrap_or_default();
                    let target = first
                        .url
                        .replace(' ', "%20")
                        .replace('(', "%28")
                        .replace(')', "%29")
                        .replace('<', "%3C")
                        .replace('>', "%3E");
                    let alt = first
                        .alt
                        .replace('\\', "\\\\")
                        .replace('[', "\\[")
                        .replace(']', "\\]");
                    format!("![{alt}]({target}{title})")
                } else {
                    self.image_html(first)
                };
                self.doc.replace(first.range.clone(), &syntax);
                self.changed(true, w, cx)
            }
            "image-copy" | "image-all" | "move-images-all" => self.spawn_job(
                w,
                id,
                "openPanel",
                json!({"folder":true,"dir":self.file.folder}),
            ),
            "upload-one" if first.remote() => {
                self.start_image_batch("image-rehost", Path::new(""), list, w, cx)
            }
            "upload-one" | "upload-all" => self.upload_images(Some(list), w, cx),
            _ => (),
        }
    }
    pub(super) fn replace_images(
        &mut self,
        urls: Vec<(Range<usize>, String)>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.doc.rewrite_destinations(urls) {
            self.changed(true, w, cx);
        }
    }
    pub(super) fn copy(&mut self, id: &str, w: &Window) {
        let d = self.active();
        if self.field.is_some() {
            if !d.sel.empty() {
                mac::clipboard(&d.selected(), None);
                if id == "cut" {
                    self.active_mut().insert("")
                }
            }
            return;
        }
        let line = (d.sel.empty()
            && matches!(id, "copy" | "cut")
            && self.prefs.on("copyLine")
            && !d.is_empty())
        .then(|| {
            let mut span = d.current();
            if span.end < d.len() {
                span.end = d.line_bounds(d.line(span.start) + 1).start;
            }
            span
        });
        let s = if let Some(span) = &line {
            if span.is_empty() && span.start > 0 {
                d.slice(d.line_bounds(d.line(span.start) - 1).end..span.end)
            } else {
                d.slice(span.clone())
            }
        } else if id == "code-copy" {
            self.fence_text().map(|r| d.slice(r)).unwrap_or_default()
        } else if id == "copy-table" {
            Table::current(d).map_or_else(String::new, |t| d.slice(t.range))
        } else if d.sel.empty() {
            if matches!(id, "copy" | "cut") {
                return;
            }
            d.source()
        } else {
            d.selected()
        };
        if id == "copy-image" {
            self.spawn_job(
                w,
                "copy-render",
                "export",
                export::make_request(
                    &s,
                    &self.prefs,
                    &self.theme,
                    self.file.path.as_deref(),
                    None,
                    "copy-image",
                    &self.title(),
                ),
            );
            return;
        }
        if matches!(id, "copy-md" | "code-copy" | "copy-table") || self.modes.source {
            mac::clipboard(&s, None)
        } else if id == "copy-text" {
            mac::clipboard(&export::plain(&s), None)
        } else {
            let rich = export::body(
                &s,
                &self.prefs,
                self.file.path.as_deref(),
                id == "copy-word",
            );
            let public = if id == "copy-html" {
                rich.clone()
            } else if self.prefs.on("copySource") && matches!(id, "copy" | "cut") {
                s.clone()
            } else {
                export::plain(&s)
            };
            let source = if id == "copy-html" { &public } else { &s };
            let generation = mac::call(
                "copy",
                json!({"text":public,"markdown":source,
                "html":(id!="copy-html").then_some(&rich)}),
            );
            // Make the synchronous pasteboard immediately usable. Only replace
            // its rich representation if no subsequent copy has taken place.
            if id == "copy-word" || rich.contains("data-mt=") {
                let kind = if matches!(id, "copy-html" | "copy-plain-html") {
                    "plain"
                } else {
                    "html"
                };
                let mut args = export::make_request(
                    &s,
                    &self.prefs,
                    &self.theme,
                    self.file.path.as_deref(),
                    None,
                    kind,
                    &self.title(),
                );
                args["clipboard"] =
                    json!({"id":id,"text":public,"markdown":s,"generation":generation});
                self.spawn_job(w, "copy-rich", "export", args);
            }
        }
        if id == "cut" && !self.doc.readonly {
            if let Some(mut span) = line {
                if span.start > 0
                    && span.end == self.doc.len()
                    && span.end == self.doc.current().end
                {
                    span.start = self.doc.line_bounds(self.doc.line(span.start) - 1).end;
                }
                self.doc.replace(span, "")
            } else if self.modes.source || !Table::replace_cells(&mut self.doc, "") {
                self.doc.insert("")
            }
        }
    }
    pub(super) fn paste(&mut self, plain: bool, w: &mut Window, cx: &mut Context<Self>) {
        let value = mac::call("paste", json!({}));
        let public = value["text"].as_str().unwrap_or("");
        // A selection replacing an entire document or an entire image is in
        // its enclosing paragraph, even when the head is on an image URL.
        let selection = self.doc.sel.range();
        let line = &self.doc.index.lines[self.doc.line(self.doc.cursor())];
        let whole = !selection.is_empty()
            && ((selection.start == 0 && selection.end == self.doc.len())
                || (matches!(line.kind, Kind::Image(_) | Kind::Html | Kind::MathSingle)
                    && selection.start <= line.start
                    && line.end() <= selection.end));
        let plain = plain || !whole && self.literal_context() && !public.is_empty();
        let text = if !plain && !self.modes.source && self.field.is_none() && value["ours"] == true
        {
            value["markdown"].as_str().unwrap_or(public)
        } else {
            public
        };
        if self.field.is_none() && !self.modes.source && !plain {
            if let Some(paths) = value["files"].as_array()
                && paths.len() > 1
            {
                let paths: Vec<_> = paths
                    .iter()
                    .filter_map(Value::as_str)
                    .map(PathBuf::from)
                    .collect();
                if paths.iter().all(|p| Self::image_file(p)) {
                    self.insert_images(&paths, w, cx);
                    return;
                }
            }
            if let Some(s) = value["file"].as_str()
                && !s.is_empty()
            {
                self.insert_file(Path::new(s), w, cx);
                return;
            }
            if value["image"].as_bool() == Some(true) && text.is_empty() {
                let dir = if self.prefs.on("applyLocal") {
                    self.image_dir()
                } else {
                    storage::root().join("Images")
                };
                let _ = fs::create_dir_all(&dir);
                let path = storage::unique_path(&dir, &format!("image-{}", storage::now()), "png");
                if mac::call("paste-image", json!({"path":path})).as_bool() == Some(true) {
                    self.insert_file(&path, w, cx)
                } else {
                    self.notify(self.tr("Couldn’t paste the image", "无法粘贴图片"))
                }
                return;
            }
            if text.contains('\t') && Table::paste(&mut self.doc, text) {
                return;
            }
            if !self.doc.sel.empty()
                && (text.starts_with("http://") || text.starts_with("https://"))
                && !text.contains(char::is_whitespace)
            {
                self.doc
                    .insert(&format!("[{}]({text})", self.doc.selected()));
                return;
            }
            if !value["ours"].as_bool().unwrap_or(false)
                && let Some(html) = value["html"].as_str()
                && !html.is_empty()
            {
                self.spawn_job(
                    w,
                    "html-paste",
                    "paste-html",
                    json!({"content":html,"text":text}),
                );
                return;
            }
        }
        if !text.is_empty() {
            if self.field.is_some() {
                self.active_mut().insert(&text.replace(['\r', '\n'], " "))
            } else if self.modes.source
                || (!Table::replace_cells(&mut self.doc, text)
                    && !Table::paste(&mut self.doc, text))
            {
                let start = self.doc.sel.range().start;
                self.doc.insert(text);
                if !plain && !self.modes.source {
                    self.inserted_remote_images(start..self.doc.cursor(), w, cx);
                }
            }
        }
    }
    fn imported_text(&mut self, text: String, w: &mut Window, cx: &mut Context<Self>) {
        if !self.settings
            && self.file.path.is_none()
            && self.doc.is_empty()
            && !self.doc.dirty()
            && !self.doc.readonly
            && self.pending.is_none()
        {
            self.field = None;
            self.spelling = spelling::Spelling::default();
            self.doc = Document::new(&text);
            self.pending_syntax.apply(&mut self.prefs);
            self.doc.apply_markdown(&self.prefs);
            self.doc.unsaved();
            if !self.modes.source {
                self.doc.to(self.doc.content_position(0), false)
            }
            self.last_title.clear();
            self.scroll = 0.;
            self.scroll_x = 0.;
            self.notice = None;
            self.changed(true, w, cx)
        } else {
            self.new_window(Start::Text(text), false, w, cx)
        }
    }
    pub fn import_file(&mut self, path: PathBuf, w: &mut Window, cx: &mut Context<Self>) {
        if storage::markdown(&path) {
            self.open_path(path, w, cx);
            return;
        }
        if path
            .extension()
            .is_some_and(|v| v.eq_ignore_ascii_case("html") || v.eq_ignore_ascii_case("htm"))
        {
            match fs::read_to_string(path) {
                Ok(html) => self.spawn_job(w, "html-import", "paste-html", json!({"content":html})),
                Err(e) => self.notify(e.to_string()),
            }
            return;
        }
        let tool = pandoc(&self.prefs);
        self.notify(self.tr("Importing…", "正在导入…"));
        cx.spawn_in(w, async move |this, app| {
            let output = app
                .background_executor()
                .spawn(async move {
                    execute(
                        Process::new(tool)
                            .arg("--wrap=none")
                            .arg("-t")
                            .arg("gfm+tex_math_dollars")
                            .arg(path),
                        None,
                    )
                })
                .await;
            let _ = this.update_in(app, |ui, w, cx| {
                match output {
                    Ok(text) => ui.imported_text(text, w, cx),
                    Err(err) => ui.notify(err),
                }
                cx.notify()
            });
        })
        .detach()
    }
    pub(super) fn export_action(&mut self, id: &str, w: &mut Window, cx: &mut Context<Self>) {
        if id == "page-setup" {
            self.spawn_job(w, id, "page-setup", json!({}));
            return;
        }
        if id == "print" {
            self.perform_export(id, None, w, cx);
            return;
        }
        let previous = if matches!(id, "export-previous" | "export-again") {
            let Some(last) = self.last_export.clone() else {
                return;
            };
            Some(last)
        } else {
            None
        };
        let token = previous
            .as_ref()
            .map_or_else(|| id.trim_start_matches("export-"), |(kind, _)| kind);
        let Some(profile) = export::profiles::resolve(&self.prefs, token) else {
            self.last_export = None;
            self.menu_state = 0;
            return;
        };
        let p = self.prefs.scoped(token);
        let destination = profile.destination(&p);
        if destination == "None" {
            self.perform_export(token, None, w, cx);
            return;
        }
        let last = previous.as_ref().and_then(|(_, path)| path.as_ref());
        if id == "export-again"
            && let Some(path) = last
            && (destination == "Folder") == path.is_dir()
        {
            self.perform_export(token, Some(path.clone()), w, cx);
            return;
        }
        let action = format!("export-{token}");
        if destination == "Folder" {
            let dir = last
                .filter(|d| d.is_dir())
                .cloned()
                .or_else(|| export::profiles::folder(&p, self.file.path.as_deref(), None))
                .or_else(|| self.file.folder.clone());
            self.spawn_job(w, &action, "openPanel", json!({"dir":dir,"folder":true}));
            return;
        }
        let ext = profile.ext(&p);
        let title = self.title();
        let stem = Path::new(&title)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or(&title);
        let name = last
            .filter(|p| !p.is_dir())
            .map(|p| storage::name(p))
            .unwrap_or_else(|| {
                if ext.is_empty() {
                    stem.to_owned()
                } else {
                    format!("{stem}.{ext}")
                }
            });
        self.panel(&action, Some(&name), w)
    }
    pub fn perform_export(
        &mut self,
        kind: &str,
        dest: Option<PathBuf>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(p) = &dest
            && self.file.path.as_ref() == Some(&storage::canonical(p))
        {
            self.notify(self.tr("Choose a different output file", "请选择其他文件作为输出"));
            return;
        }
        let token = kind.to_owned();
        let effective = self.prefs.scoped(kind);
        let profile = export::profiles::resolve(&self.prefs, kind);
        if kind != "print" && profile.is_none() {
            self.notify(self.tr("This export item was removed", "该导出项已移除"));
            return;
        }
        let kind = profile.as_ref().map_or("print", |p| p.kind.as_str());
        let text = self.doc.source();
        if matches!(kind, "print" | "image" | "pdf" | "html" | "plain") {
            let args = export::make_request(
                &text,
                &effective,
                &self.theme,
                self.file.path.as_deref(),
                dest.as_deref(),
                kind,
                &self.title(),
            );
            self.spawn_job(w, &format!("rendered:{token}"), "export", args);
            self.notify(self.tr("Preparing document…", "正在准备文档…"));
            return;
        }
        let Some(profile) = profile else { return };
        let mode = profile.destination(&effective);
        if mode != "None"
            && dest
                .as_ref()
                .is_none_or(|d| (mode == "Folder") != d.is_dir())
        {
            self.notify(self.tr("Select an output location", "请选择导出位置"));
            return;
        }
        let file = mode == "File";
        let show = profile.kind == "custom" && effective.on("showOutput");
        let tool = pandoc(&effective);
        let document = self.file.path.clone();
        let folder = self
            .file
            .path
            .as_deref()
            .and_then(Path::parent)
            .map(Path::to_owned)
            .or_else(|| self.file.folder.clone());
        self.notify(self.tr("Exporting…", "正在导出…"));
        cx.spawn_in(w, async move |this, app| {
            let result = app
                .background_executor()
                .spawn(async move {
                    let output = if file {
                        Some(
                            storage::ExternalOutput::new(dest.as_ref().unwrap())
                                .map_err(|e| e.to_string())?,
                        )
                    } else {
                        None
                    };
                    let target = output
                        .as_ref()
                        .map(storage::ExternalOutput::staged)
                        .or_else(|| dest.clone())
                        .unwrap_or_default();
                    let mut proc =
                        profile.program(&effective, &tool, document.as_deref(), &target)?;
                    if let Some(folder) = folder {
                        proc.current_dir(folder);
                    }
                    let input = profile.input(text, &effective);
                    let stdout = execute(&mut proc, Some(input))?;
                    if let Some(output) = output {
                        output.publish().map_err(|e| e.to_string())?;
                    }
                    Ok::<_, String>((token, dest, stdout))
                })
                .await;
            let _ = this.update_in(app, |ui, _, cx| {
                match result {
                    Ok((k, p, stdout)) => {
                        ui.export_done(&k, p);
                        if show && ui.overlay.dialog.is_none() {
                            ui.prompt(
                                "command-output",
                                ui.tr("Command Output", "命令输出"),
                                &stdout,
                                &[],
                                ui.tr("Copy Output", "复制输出"),
                                "",
                            )
                        }
                    }
                    Err(err) => ui.notify(err),
                }
                cx.notify()
            });
        })
        .detach()
    }
    fn export_done(&mut self, kind: &str, path: Option<PathBuf>) {
        self.notify(format!(
            "{}  {}",
            self.tr("Exported", "导出成功"),
            path.as_deref().map(storage::name).unwrap_or_default()
        ));
        let Some(profile) = export::profiles::resolve(&self.prefs, kind) else {
            return;
        };
        let p = self.prefs.scoped(kind);
        if let Some(path) = &path {
            if p.on("revealExport") {
                if path.is_dir() {
                    mac::open(path)
                } else {
                    mac::call("reveal", json!({"path":path}));
                }
            }
            if p.on("openExport") && profile.kind != "custom" {
                mac::open(path)
            }
        }
        self.last_export = Some((kind.into(), path));
        self.menu_state = 0
    }
    pub(super) fn transfer_result(
        &mut self,
        job: Job,
        value: Value,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let path = value["path"].as_str().map(PathBuf::from);
        match job.action.as_str() {
            "image-pref-folder" if self.settings => {
                if let Some(folder) = path.filter(|p| p.is_dir()) {
                    self.prefs.set("imageFolder", folder.to_string_lossy());
                    self.apply_prefs(w, cx)
                }
            }
            s if s.starts_with("preset-file:") => {
                if let Some(p) = path {
                    self.preset_path(&s[12..], &p, w, cx)
                }
            }
            "mathml" => {
                if let (Some(text), Some(generation)) =
                    (value["mathml"].as_str(), value["generation"].as_i64())
                {
                    mac::call(
                        "copy",
                        json!({"text":text,"generation":generation,"ticket":job.id}),
                    );
                }
            }
            "html-import" | "html-paste" => {
                let text = value["text"].as_str().unwrap_or_default();
                if text.is_empty() {
                    return;
                }
                if job.action == "html-import" {
                    self.imported_text(text.into(), w, cx)
                } else if self.doc.index.generation == job.rev && self.doc.sel == job.selection {
                    if !Table::paste(&mut self.doc, text) {
                        let start = self.doc.sel.range().start;
                        self.doc.insert(text);
                        self.inserted_remote_images(start..self.doc.cursor(), w, cx);
                    }
                    self.changed(true, w, cx)
                }
            }
            "image-root" | "image-copy-folder"
                if job.rev == self.doc.index.generation && !self.doc.readonly =>
            {
                if let Some(root) = path {
                    if job.action == "image-root" {
                        self.set_image_root(&root);
                    } else {
                        self.set_copy_folder(&root);
                    }
                    self.changed(true, w, cx)
                }
            }
            "image-copy" | "image-all" | "move-images-all" | "image-rename"
                if job.rev == self.doc.index.generation && !self.doc.readonly =>
            {
                if let Some(dest) = path {
                    self.transfer_images(&job.action, &dest, w, cx)
                }
            }
            "figure-png" | "figure-jpg" | "figure-svg" => {
                if let Some(dest) = path
                    && job.rev == self.doc.index.generation
                    && job.selection == self.doc.sel
                {
                    self.save_figure(&job.action[7..], &dest, w)
                }
            }
            "saved-figure" => self.notify(self.tr("Image saved", "图片已保存")),
            "copy-render" if value["changed"] != false => {
                self.notify(self.tr("Image copied", "已复制为图片"))
            }
            s if s.starts_with("export-") => self.perform_export(&s[7..], path, w, cx),
            s if s.starts_with("rendered:") => {
                if let Some(p) = path {
                    self.export_done(&s[9..], Some(p))
                } else {
                    self.notice = None
                }
            }
            _ => (),
        }
    }
}

impl Editor {
    pub(super) fn trash_current_image(&mut self) {
        if self.doc.readonly {
            return;
        }
        let Some(item) = self.image_refs(false).pop() else {
            return;
        };
        let Some(path) = self
            .image_path(&item.url)
            .filter(|p| p.is_file() && Self::image_file(p))
        else {
            return;
        };
        let result = mac::call("trash", json!({"path":path}));
        if let Some(error) = result.as_str() {
            self.notify(error);
            return;
        }
        self.doc.replace(item.range, "");
        self.media.clear();
    }
    pub fn set_image_root(&mut self, dir: &Path) {
        self.set_image_property("typora-root-url", Some(dir), false);
    }
    pub fn set_copy_folder(&mut self, dir: &Path) {
        self.set_image_property(COPY_KEY, Some(dir), false);
    }
    pub(super) fn set_document_upload(&mut self, upload: bool) {
        self.set_image_property(COPY_KEY, None, upload);
    }
    fn set_image_property(&mut self, key: &str, dir: Option<&Path>, upload: bool) {
        if self.doc.readonly {
            return;
        }
        let mut entry = String::new();
        if upload {
            entry = format!("{key}: upload");
        } else if let Some(dir) = dir {
            let mut value = if let Some(parent) = self.file.path.as_deref().and_then(Path::parent) {
                storage::relative(dir, parent)
            } else {
                dir.to_string_lossy().into_owned()
            };
            if value.is_empty() {
                value.push('.')
            }
            if key == COPY_KEY && matches!(value.as_str(), "upload" | "ipic") {
                value.insert_str(0, "./");
            }
            if value.contains(['\n', '\r']) {
                self.notify(self.tr("Unsupported path", "不支持此路径"));
                return;
            }
            entry = format!("{key}: {}", json!(value));
        }
        let e = self.doc.eol;
        let d = &mut self.doc;
        let (range, text) = if d.index.lines[0].kind == Kind::Meta {
            let group = d.index.group(0);
            let key_line = group.rev().find(|&n| {
                d.index.lines[n]
                    .raw
                    .split_once(':')
                    .is_some_and(|(name, _)| name.trim_end() == key)
            });
            if let Some(n) = key_line {
                if entry.is_empty() {
                    (
                        d.index.lines[n].start..d.index.lines[n + 1].start,
                        String::new(),
                    )
                } else {
                    (d.line_bounds(n), entry)
                }
            } else if !entry.is_empty() {
                let p = d.index.lines[1].start;
                (p..p, format!("{entry}{e}"))
            } else {
                return;
            }
        } else if !entry.is_empty() {
            (0..0, format!("---{e}{entry}{e}---{e}{e}"))
        } else {
            return;
        };
        if d.slice(range.clone()) == text {
            return;
        }
        let shifted = |p: usize| {
            if p >= range.end {
                p.saturating_add_signed(text.len() as isize - range.len() as isize)
            } else if p > range.start {
                range.start
            } else {
                p
            }
        };
        let sel = Selection {
            anchor: shifted(d.sel.anchor),
            head: shifted(d.sel.head),
        };
        d.replace(range, &text);
        d.select(sel);
        self.media.clear();
    }
    pub fn transfer_images(
        &mut self,
        id: &str,
        dest: &Path,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.doc.readonly
            || self.doc.marked.is_some()
            || !matches!(
                id,
                "image-rename" | "move-images-all" | "image-all" | "image-copy"
            )
        {
            return;
        }
        let refs = self.image_refs(id != "image-copy");
        self.start_image_batch(id, dest, refs, w, cx);
    }
    fn start_image_batch(
        &mut self,
        id: &str,
        dest: &Path,
        refs: Vec<ImageRef>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut seen = HashSet::new();
        let urls = refs
            .iter()
            .filter(|item| id != "image-rename" && item.remote() && seen.insert(&item.url))
            .map(|item| item.url.clone())
            .collect();
        let mut batch = ImageBatch {
            action: id.to_string(),
            dest: dest.to_owned(),
            generation: self.doc.index.generation,
            document: self.file.path.clone(),
            staging: None,
            refs,
            urls,
            running: None,
            downloaded: Default::default(),
            errors: Vec::new(),
        };
        if batch.urls.is_empty() {
            self.apply_image_batch(&mut batch, w, cx);
            return;
        }
        if !self.prefs.on("online") {
            batch.errors.push(
                self.tr("Remote images disabled", "已关闭加载网络图片")
                    .into(),
            );
            self.apply_image_batch(&mut batch, w, cx);
            return;
        }
        if self.image_batch.is_some() {
            self.notify(self.tr("A download is already in progress", "已有图片正在下载"));
            return;
        }
        if id == "image-rehost" {
            match upload::UploadFolder::create() {
                Ok(folder) => {
                    batch.dest = folder.0.clone();
                    batch.staging = Some(folder);
                }
                Err(e) => {
                    self.notify(e);
                    return;
                }
            }
        } else if let Err(e) = fs::create_dir_all(dest) {
            self.notify(e.to_string());
            return;
        }
        batch.start_next();
        self.image_batch = Some(batch);
        self.notify(self.tr("Downloading images…", "正在下载图片…"));
    }
    pub(super) fn poll_image_batch(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(batch) = self.image_batch.as_mut() else {
            return;
        };
        if self.doc.readonly
            || self.doc.marked.is_some()
            || !self.prefs.on("online")
            || batch.document != self.file.path
            || batch.generation != self.doc.index.generation
        {
            self.image_batch = None;
            self.notify(self.tr(
                "Download stopped. Image links were not changed.",
                "下载已停止，未更改图片链接。",
            ));
            cx.notify();
            return;
        }
        let Some(id) = batch.running else { return };
        let Some(value) = mac::take(id) else { return };
        batch.running = None;
        let url = batch.urls.pop_front().unwrap();
        if let Some(ext) = value["ext"].as_str() {
            let target = batch.local_name(&url, ext);
            if let Some(error) = mac::call("store-image", json!({"id":id,"path":target})).as_str() {
                batch.errors.push(error.into());
            } else {
                batch.downloaded.insert(url, target);
            }
        } else {
            batch
                .errors
                .push(value["error"].as_str().unwrap_or("Invalid image").into());
        }
        if batch.urls.is_empty() {
            let mut finished = self.image_batch.take().unwrap();
            self.apply_image_batch(&mut finished, w, cx);
            cx.notify();
        } else {
            batch.start_next();
        }
    }
    fn apply_image_batch(
        &mut self,
        batch: &mut ImageBatch,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.doc.readonly || self.doc.marked.is_some() {
            return;
        }
        let id = batch.action.as_str();
        if id == "image-rehost" {
            if let Some(error) = batch.errors.pop() {
                self.notify(error);
                return;
            }
            let Some(stage) = batch.staging.take() else {
                return;
            };
            // Only use the checked downloads. Never resolve unrelated paths from
            // pasted HTML/Markdown against the user's files for auto-upload.
            for image in &mut batch.refs {
                let Some(file) = batch
                    .downloaded
                    .get(&image.url)
                    .and_then(|path| url::Url::from_file_path(path).ok())
                else {
                    return;
                };
                image.url = file.to_string();
            }
            self.upload_files(Some(std::mem::take(&mut batch.refs)), Some(stage), w, cx);
            return;
        }
        let dest = batch.dest.as_path();
        let moving = matches!(id, "move-images-all" | "image-rename");
        let single = id == "image-rename";
        let selected = if single {
            self.image_refs(false)
                .pop()
                .and_then(|r| self.image_path(&r.url))
                .map(|p| storage::canonical(&p))
        } else {
            None
        };
        if single && (selected.is_none() || !Self::image_file(dest)) {
            self.notify(self.tr("Choose an image file name", "请选择图片文件名"));
            return;
        }
        let list = std::mem::take(&mut batch.refs);
        let mut changes = Vec::new();
        let mut moved = std::collections::HashMap::<PathBuf, PathBuf>::new();
        let mut errors = std::mem::take(&mut batch.errors);
        for item in list {
            if let Some(path) = batch.downloaded.get(&item.url) {
                let url = self.updated_url(&item, path);
                changes.push((item.pos, url));
                continue;
            }
            let Some(source) = self.image_path(&item.url).filter(|p| Self::image_file(p)) else {
                continue;
            };
            let source = storage::canonical(&source);
            if single && selected.as_ref() != Some(&source) {
                continue;
            }
            let target = if let Some(path) = moved.get(&source) {
                path.clone()
            } else if !source.is_file() {
                errors.push(storage::name(&source));
                continue;
            } else if moving {
                let target = if single {
                    dest.to_owned()
                } else {
                    if source.parent() == Some(storage::canonical(dest).as_path()) {
                        continue;
                    }
                    storage::unique_path(
                        dest,
                        source
                            .file_stem()
                            .and_then(|s| s.to_str())
                            .unwrap_or("image"),
                        source.extension().and_then(|s| s.to_str()).unwrap_or("png"),
                    )
                };
                if source == target {
                    continue;
                }
                if target.exists() {
                    errors.push(self.tr("Name already in use", "名称已被占用").into());
                    continue;
                }
                if let Some(error) =
                    mac::call("move-exclusive", json!({"path":source,"dest":target})).as_str()
                {
                    errors.push(error.to_string());
                    continue;
                }
                target
            } else {
                match Self::copy_local(&source, dest) {
                    Ok(path) => path,
                    Err(e) => {
                        errors.push(e.to_string());
                        continue;
                    }
                }
            };
            moved.insert(source, target.clone());
            let url = self.updated_url(&item, &target);
            changes.push((item.pos, url))
        }
        if let Some(error) = errors.first() {
            self.notify(format!(
                "{}  {}",
                self.tr("Image operation failed", "图片操作失败"),
                error
            ))
        }
        if errors.is_empty() && !batch.downloaded.is_empty() {
            self.notify(self.tr("Images saved", "图片已保存"));
        }
        if !changes.is_empty() {
            self.media.clear();
            self.replace_images(changes, w, cx)
        }
    }
}
