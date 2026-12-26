use crate::document::Document;
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, OpenOptions},
    io::{self, Write},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};
pub fn root() -> PathBuf {
    std::env::var_os("MILKTOWN_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_default())
                .join("Library/Application Support/Milktown 2")
        })
}
pub fn now() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
}
pub fn markdown(path: &Path) -> bool {
    matches!(
        path.extension()
            .and_then(|v| v.to_str())
            .unwrap_or("")
            .to_ascii_lowercase()
            .as_str(),
        "md" | "markdown"
            | "mdown"
            | "mkdn"
            | "mdx"
            | "mkd"
            | "mdwn"
            | "mdtxt"
            | "txt"
            | "text"
            | "rmd"
            | "qmd"
    )
}
pub fn canonical(p: &Path) -> PathBuf {
    if let Ok(resolved) = p.canonicalize() {
        return resolved;
    }
    // A missing leaf still has the identity of its parent, e.g. /var vs /private/var.
    for dir in p.ancestors().skip(1) {
        if let Ok(root) = dir.canonicalize()
            && let Ok(tail) = p.strip_prefix(dir)
        {
            return root.join(tail);
        }
    }
    p.to_path_buf()
}
pub fn name(p: &Path) -> String {
    p.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}
fn copy_metadata(source: &fs::File, target: &fs::File) -> io::Result<()> {
    use std::os::fd::AsRawFd;
    unsafe extern "C" {
        fn fcopyfile(from: i32, to: i32, state: *mut std::ffi::c_void, flags: u32) -> i32;
    }
    const COPYFILE_ACL: u32 = 1;
    const COPYFILE_XATTR: u32 = 1 << 2;
    // Preserve Finder tags, extended attributes and access restrictions on the
    // new inode. The replacement must have its own modification time.
    target.set_permissions(source.metadata()?.permissions())?;
    // SAFETY: both borrowed file descriptors are live throughout fcopyfile.
    let status = unsafe {
        fcopyfile(
            source.as_raw_fd(),
            target.as_raw_fd(),
            std::ptr::null_mut(),
            COPYFILE_ACL | COPYFILE_XATTR,
        )
    };
    if status == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}
// A file appearing between the existence check and rename must not be lost.
// macOS has no-clobber rename for both directories and files.
pub fn move_new(old: &Path, new: &Path) -> io::Result<()> {
    use std::{
        ffi::{CString, c_char},
        os::unix::ffi::OsStrExt,
    };
    unsafe extern "C" {
        fn renamex_np(old: *const c_char, new: *const c_char, flags: u32) -> i32;
    }
    const RENAME_EXCL: u32 = 4;
    let src = CString::new(old.as_os_str().as_bytes())?;
    let dst = CString::new(new.as_os_str().as_bytes())?;
    // SAFETY: both paths are NUL-terminated and immutable for the duration of the call.
    let result = unsafe { renamex_np(src.as_ptr(), dst.as_ptr(), RENAME_EXCL) };
    if result == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

/// An external converter writes into a private sibling directory. Preserve the
/// selected basename/extension, then publish only a complete, regular file.
pub struct ExternalOutput {
    folder: PathBuf,
    path: PathBuf,
    original: Option<Stamp>,
}
impl ExternalOutput {
    pub fn new(dest: &Path) -> io::Result<Self> {
        use std::os::unix::fs::DirBuilderExt;
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let path = canonical(dest);
        let parent = path
            .parent()
            .ok_or_else(|| io::Error::other("Invalid output path"))?;
        let original = stamp(&path);
        let folder = parent.join(format!(
            ".milktown-export-{}-{}-{}",
            std::process::id(),
            now(),
            COUNT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::DirBuilder::new().mode(0o700).create(&folder)?;
        Ok(Self {
            folder,
            path,
            original,
        })
    }
    pub fn staged(&self) -> PathBuf {
        self.folder.join(self.path.file_name().unwrap_or_default())
    }
    pub fn publish(self) -> io::Result<()> {
        let tmp = self.staged();
        let info = fs::symlink_metadata(&tmp)?;
        if !info.is_file() || info.nlink() != 1 {
            return Err(io::Error::other("Expected a regular output file"));
        }
        let file = OpenOptions::new().read(true).write(true).open(&tmp)?;
        if self.original.is_some() {
            copy_metadata(&fs::File::open(&self.path)?, &file)?
        }
        file.sync_all()?;
        if stamp(&self.path) != self.original {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "The output file changed during export",
            ));
        }
        if self.original.is_some() {
            fs::rename(tmp, &self.path)
        } else {
            move_new(&tmp, &self.path)
        }
    }
}
impl Drop for ExternalOutput {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

pub fn atomic_write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    atomic_replace(path, bytes, stamp(path))
}
fn atomic_replace(path: &Path, bytes: &[u8], expected: Option<Stamp>) -> io::Result<()> {
    static UNIQUE: AtomicUsize = AtomicUsize::new(0);
    let path = canonical(path);
    let dir = path.parent().unwrap_or(Path::new("."));
    fs::create_dir_all(dir)?;
    let tmp = dir.join(format!(
        ".milktown-{}-{}-{}.tmp",
        std::process::id(),
        now(),
        UNIQUE.fetch_add(1, Ordering::Relaxed)
    ));
    let mut f = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&tmp)?;
    let result = (|| {
        f.write_all(bytes)?;
        if stamp(&path) != expected {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "The file was changed before saving",
            ));
        }
        if expected.is_some() {
            copy_metadata(&fs::File::open(&path)?, &f)?
        }
        f.sync_all()?;
        if stamp(&path) != expected {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "The file was changed while saving",
            ));
        }
        if expected.is_some() {
            fs::rename(&tmp, &path)?
        } else {
            move_new(&tmp, &path)?
        }
        if let Ok(folder) = fs::File::open(dir) {
            let _ = folder.sync_all();
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}
pub fn write_json(path: &Path, object: &impl Serialize) -> io::Result<()> {
    atomic_write(path, &serde_json::to_vec_pretty(object)?)
}
pub fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Option<T> {
    serde_json::from_slice(&fs::read(path).ok()?).ok()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stamp {
    inode: u64,
    second: i64,
    nano: i64,
    len: u64,
}
pub fn stamp(p: &Path) -> Option<Stamp> {
    let meta = fs::metadata(p).ok()?;
    Some(Stamp {
        inode: meta.ino(),
        second: meta.mtime(),
        nano: meta.mtime_nsec(),
        len: meta.len(),
    })
}
#[derive(Serialize, Deserialize)]
pub struct Recovery {
    pub path: Option<PathBuf>,
    pub text: String,
    pub caret: usize,
    #[serde(default)]
    pub crlf: Option<bool>,
    #[serde(default)]
    pub anchor: Option<usize>,
    pub stamp: Option<Stamp>,
    #[serde(default = "default_encoding")]
    pub encoding: String,
}
pub struct FileState {
    reference: Option<String>,
    pub path: Option<PathBuf>,
    pub saved: Option<Stamp>,
    pub recovery: PathBuf,
    pub recorded: u64,
    pub conflict: bool,
    pub folder: Option<PathBuf>,
    pub encoding: String,
}
impl Default for FileState {
    fn default() -> Self {
        Self::new()
    }
}
impl FileState {
    pub fn new() -> Self {
        static DOC: AtomicUsize = AtomicUsize::new(0);
        let id = format!(
            "{}-{}-{}.json",
            now(),
            std::process::id(),
            DOC.fetch_add(1, Ordering::Relaxed)
        );
        Self {
            path: None,
            reference: None,
            saved: None,
            recovery: root().join("Recovery").join(id),
            recorded: 0,
            conflict: false,
            folder: None,
            encoding: default_encoding(),
        }
    }
    pub fn load(&mut self, path: &Path) -> io::Result<Document> {
        self.load_as(path, None)
    }
    pub fn load_as(&mut self, path: &Path, encoding: Option<&str>) -> io::Result<Document> {
        let path = canonical(path);
        let before = stamp(&path);
        let (text, encoding) = read_document(&path, encoding)?;
        if before != stamp(&path) {
            return Err(io::Error::other("File changed while opening"));
        }
        let mut doc = Document::new(&text);
        doc.readonly = fs::metadata(&path)?.permissions().readonly();
        self.discard();
        self.encoding = encoding;
        self.saved = before;
        self.reference = path
            .to_str()
            .and_then(|s| crate::mac::file_reference(s, false));
        self.path = Some(path.clone());
        self.conflict = false;
        if self
            .folder
            .as_ref()
            .is_none_or(|dir| !path.starts_with(dir))
        {
            self.folder = path.parent().map(Path::to_path_buf)
        }
        Ok(doc)
    }
    pub fn moved_to(&self) -> Option<PathBuf> {
        let old = self.path.as_ref()?;
        // A replacement at the old name takes precedence over any editor backup.
        if old.try_exists().ok()? {
            return None;
        }
        let path = PathBuf::from(crate::mac::file_reference(
            self.reference.as_deref()?,
            true,
        )?);
        if path == *old || !path.is_file() || stamp(&path)?.inode != self.saved.as_ref()?.inode {
            return None;
        }
        Some(canonical(&path))
    }
    pub fn external(&self) -> bool {
        self.path.as_ref().is_some_and(|p| stamp(p) != self.saved)
    }
    pub fn discard(&mut self) {
        let _ = fs::remove_file(&self.recovery);
        self.recorded = 0
    }
    pub fn checkpoint(&mut self, doc: &Document) -> io::Result<()> {
        if !doc.dirty() {
            if self.recorded != 0 {
                self.discard()
            }
            return Ok(());
        }
        if self.recorded == doc.revision.wrapping_add(1) || doc.marked.is_some() {
            return Ok(());
        }
        let rec = Recovery {
            path: self.path.clone(),
            text: doc.disk_text(),
            caret: doc.cursor(),
            crlf: Some(doc.eol == "\r\n"),
            anchor: Some(doc.sel.anchor),
            stamp: self.saved.clone(),
            encoding: self.encoding.clone(),
        };
        write_json(&self.recovery, &rec)?;
        self.recorded = doc.revision.wrapping_add(1);
        Ok(())
    }
    pub fn restore(path: PathBuf, rec: Recovery) -> (Self, Document) {
        let mut file = Self::new();
        file.folder = rec
            .path
            .as_deref()
            .and_then(Path::parent)
            .map(Path::to_path_buf);
        file.encoding = rec.encoding;
        file.path = rec.path;
        file.saved = rec.stamp;
        file.conflict = file.external();
        if !file.conflict
            && let Some(path) = file.path.as_ref().and_then(|p| p.to_str())
        {
            file.reference = crate::mac::file_reference(path, false);
        }
        let mut doc = Document::new(&rec.text);
        if let Some(crlf) = rec.crlf {
            doc.eol = if crlf { "\r\n" } else { "\n" }
        }
        doc.select(crate::document::Selection {
            anchor: rec.anchor.unwrap_or(rec.caret),
            head: rec.caret,
        });
        doc.unsaved();
        if fs::rename(&path, &file.recovery).is_err() {
            file.recovery = path
        }
        (file, doc)
    }
    pub fn save(&mut self, doc: &mut Document, dest: &Path, force: bool) -> io::Result<()> {
        let path = canonical(dest);
        let same = self.path.as_ref() == Some(&path);
        if same && doc.readonly {
            return Err(io::Error::new(io::ErrorKind::PermissionDenied, "Read only"));
        }
        if same && self.external() && !force {
            self.conflict = true;
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "The file changed on disk",
            ));
        }
        if same && !doc.dirty() && path.is_file() && !force {
            return Ok(());
        }
        let expected = if same && !force {
            self.saved.clone()
        } else {
            stamp(&path)
        };
        let text = doc.disk_text();
        let data = if self.encoding == "UTF-8" {
            text.into_bytes()
        } else {
            encode_text(&text, &self.encoding)?
        };
        if let Err(error) = atomic_replace(&path, &data, expected) {
            if same && error.kind() == io::ErrorKind::AlreadyExists {
                self.conflict = true
            }
            return Err(error);
        }
        self.saved = stamp(&path);
        if !same {
            doc.readonly = fs::metadata(&path).is_ok_and(|info| info.permissions().readonly());
        }
        self.reference = path
            .to_str()
            .and_then(|s| crate::mac::file_reference(s, false));
        self.path = Some(path.clone());
        self.conflict = false;
        if self
            .folder
            .as_ref()
            .is_none_or(|dir| !path.starts_with(dir))
        {
            self.folder = path.parent().map(Path::to_path_buf)
        }
        doc.did_save();
        self.discard();
        Ok(())
    }
    pub fn relink(&mut self, new: PathBuf) {
        // A same-volume move keeps the inode. Keep the original version so an
        // external edit immediately before the move is still detected.
        if self.folder.as_ref().is_none_or(|dir| !new.starts_with(dir)) {
            self.folder = new.parent().map(Path::to_path_buf)
        }
        self.reference = new
            .to_str()
            .and_then(|s| crate::mac::file_reference(s, false));
        self.path = Some(new);
        self.recorded = 0;
    }
}
pub fn recoveries() -> Vec<(PathBuf, Recovery)> {
    let mut pending = Vec::new();
    for entry in fs::read_dir(root().join("Recovery"))
        .into_iter()
        .flatten()
        .flatten()
    {
        let p = entry.path();
        if p.extension().is_none_or(|e| e != "json") {
            continue;
        }
        if let Some(id) = p
            .file_stem()
            .and_then(|s| s.to_str())
            .and_then(|s| s.split('-').nth(1))
            .and_then(|n| n.parse::<i32>().ok())
        {
            unsafe extern "C" {
                fn kill(pid: i32, signal: i32) -> i32;
            }
            if id > 0 && unsafe { kill(id, 0) } == 0 {
                continue;
            }
        }
        if let Some(r) = read_json(&p) {
            pending.push((p, r))
        }
    }
    pending
}
pub fn moved_path(path: &Path, old: &Path, new: &Path) -> Option<PathBuf> {
    let rest = path.strip_prefix(old).ok()?;
    Some(if rest.as_os_str().is_empty() {
        new.to_path_buf()
    } else {
        new.join(rest)
    })
}
pub fn pinned() -> Vec<PathBuf> {
    read_json(&root().join("Pinned.json")).unwrap_or_default()
}
pub fn recent_and_pinned() -> Vec<PathBuf> {
    let mut list = pinned();
    for p in recent() {
        if !list.contains(&p) {
            list.push(p)
        }
    }
    list
}
pub fn set_pinned(path: &Path, pin: bool) -> io::Result<()> {
    let mut pins = pinned();
    pins.retain(|p| p != path);
    if pin {
        if !path.is_dir() {
            return Err(io::Error::from(io::ErrorKind::NotADirectory));
        }
        pins.push(path.to_owned())
    }
    write_json(&root().join("Pinned.json"), &pins)
}
pub fn remove_recent(path: &Path) -> io::Result<()> {
    let mut list = recent();
    list.retain(|p| p != path);
    write_json(&root().join("Recent.json"), &list)?;
    set_pinned(path, false)
}
pub fn clear_recent(including_pins: bool) -> io::Result<()> {
    let empty = Vec::<PathBuf>::new();
    write_json(&root().join("Recent.json"), &empty)?;
    write_json(&root().join("Session.json"), &empty)?;
    if including_pins {
        write_json(&root().join("Pinned.json"), &empty)?
    }
    Ok(())
}
pub fn update_recents(old: &Path, new: Option<&Path>) {
    for (file, mut list) in [("Recent.json", recent()), ("Pinned.json", pinned())] {
        let mut changed = false;
        list.retain_mut(|item| {
            if !item.starts_with(old) {
                return true;
            }
            changed = true;
            if let Some(p) = new.and_then(|p| moved_path(item, old, p)) {
                *item = p;
                true
            } else {
                false
            }
        });
        if changed {
            let mut seen = std::collections::HashSet::new();
            list.retain(|item| seen.insert(item.clone()));
            let _ = write_json(&root().join(file), &list);
        }
    }
}
pub fn remember(path: &Path, save: bool) {
    if !save {
        return;
    }
    let file = root().join("Recent.json");
    let mut recent = recent();
    recent.retain(|p| p != path);
    recent.insert(0, path.to_owned());
    recent.truncate(50);
    let _ = write_json(&file, &recent);
}
pub fn recent() -> Vec<PathBuf> {
    read_json(&root().join("Recent.json")).unwrap_or_default()
}
// Older image links generated by macOS Typora use JS escape() UTF-16
// units. Decode only non-ASCII characters. Separators and scheme characters
// must not acquire syntax through a second round of decoding.
fn legacy_image_unicode(mut url: &str) -> String {
    let mut out = String::with_capacity(url.len());
    while let Some(i) = url.find("%u") {
        out.push_str(&url[..i]);
        url = &url[i..];
        let units = url
            .as_bytes()
            .as_chunks::<6>()
            .0
            .iter()
            .map_while(|chunk| {
                let hex = std::str::from_utf8(chunk.strip_prefix(b"%u")?).ok()?;
                u16::from_str_radix(hex, 16).ok().filter(|v| *v > 127)
            })
            .collect::<Vec<_>>();
        if !units.is_empty()
            && let Ok(decoded) = String::from_utf16(&units)
        {
            out.push_str(&decoded);
            url = &url[units.len() * 6..];
        } else {
            let n = (units.len() * 6).max(2);
            out.push_str(&url[..n]);
            url = &url[n..];
        }
    }
    out.push_str(url);
    out
}
pub fn local_path(link: &str, file: Option<&Path>, base: Option<&Path>) -> Option<PathBuf> {
    let link = link.trim().trim_matches(['<', '>']);
    if link.is_empty() || link.starts_with('#') {
        return None;
    }
    if let Ok(url) = url::Url::parse(link) {
        return url.to_file_path().ok();
    }
    let path = link.split(['#', '?']).next()?;
    let local = if let Some(rel) = path.strip_prefix("~/") {
        PathBuf::from(std::env::var_os("HOME")?).join(rel)
    } else if path.starts_with('/') && base.is_some() {
        base?.join(path.trim_start_matches('/'))
    } else if Path::new(path).is_absolute() {
        PathBuf::from(path)
    } else {
        file?.parent()?.join(path)
    };
    if !path.contains('%') || local.exists() {
        return Some(local);
    }
    let mut escaped = url::Url::from_file_path(&local).ok()?.to_string();
    escaped = escaped.replace("%25", "%");
    if escaped.contains("%u") {
        escaped = legacy_image_unicode(&escaped);
    }
    url::Url::parse(&escaped).ok()?.to_file_path().ok()
}
pub fn relative(target: &Path, base: &Path) -> String {
    let t = canonical(target);
    let b = canonical(base);
    let count = t
        .components()
        .zip(b.components())
        .take_while(|(a, b)| a == b)
        .count();
    let mut parts = PathBuf::new();
    for _ in b.components().skip(count) {
        parts.push("..")
    }
    parts.extend(t.components().skip(count));
    parts.to_string_lossy().into_owned()
}
pub fn unique_path(folder: &Path, base: &str, ext: &str) -> PathBuf {
    for i in 0..u32::MAX {
        let suffix = if i == 0 {
            String::new()
        } else {
            format!("-{i}")
        };
        let file = folder.join(format!("{base}{suffix}.{ext}"));
        if !file.exists() {
            return file;
        }
    }
    unreachable!()
}

/// A per-document path must be a top-level value in a *complete* metadata
/// block. Ignore nested keys, scalar examples and unfinished front matter.
pub fn image_option<'a>(lines: impl IntoIterator<Item = &'a str>, key: &str) -> Option<String> {
    let mut lines = lines.into_iter();
    if lines.next()?.trim_start_matches('\u{FEFF}').trim_end() != "---" {
        return None;
    }
    let mut value = None;
    for line in lines {
        if matches!(line.trim_end(), "---" | "...") {
            return value;
        }
        if let Some((name, v)) = line.split_once(':')
            && name.trim_end() == key
        {
            if value.is_some() {
                return None;
            }
            let scalar = crate::markdown::metadata_scalar(v)?;
            if scalar.is_empty()
                || scalar.contains(['\0', '\n', '\r'])
                || matches!(
                    v.trim().chars().next(),
                    Some('|' | '>' | '[' | '{' | '&' | '*' | '!')
                )
            {
                return None;
            }
            value = Some(scalar);
        }
    }
    None
}

/// Typora's root URL applies to slash-prefixed image paths in the document.
pub fn image_root<'a>(
    lines: impl IntoIterator<Item = &'a str>,
    file: Option<&Path>,
) -> Option<PathBuf> {
    let root = image_option(lines, "typora-root-url")?;
    let path = if Path::new(&root).is_absolute() {
        PathBuf::from(root)
    } else {
        file?.parent()?.join(root)
    };
    Some(canonical(&path))
}

fn default_encoding() -> String {
    "UTF-8".into()
}
fn invalid_encoding(name: &str) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        format!("Cannot convert losslessly ({name})"),
    )
}
pub fn encode_text(text: &str, encoding: &str) -> io::Result<Vec<u8>> {
    Ok(match encoding {
        "UTF-8" => text.as_bytes().to_vec(),
        "UTF-16LE" => text.encode_utf16().flat_map(u16::to_le_bytes).collect(),
        "UTF-16BE" => text.encode_utf16().flat_map(u16::to_be_bytes).collect(),
        _ => {
            let encoded = crate::mac::transcode(text.as_bytes(), "UTF-8", encoding)
                .ok_or_else(|| invalid_encoding(encoding))?;
            if crate::mac::transcode(&encoded, encoding, "UTF-8").as_deref()
                != Some(text.as_bytes())
            {
                return Err(invalid_encoding(encoding));
            }
            encoded
        }
    })
}
fn decode_bytes(bytes: &[u8], encoding: &str) -> io::Result<String> {
    let from_utf8 = |v: Vec<u8>| String::from_utf8(v).map_err(|_| invalid_encoding(encoding));
    let text = match encoding {
        "UTF-8" => from_utf8(bytes.to_vec())?,
        "UTF-16LE" | "UTF-16BE" => {
            if !bytes.len().is_multiple_of(2) {
                return Err(invalid_encoding(encoding));
            }
            let units = bytes
                .as_chunks::<2>()
                .0
                .iter()
                .map(|&pair| {
                    if encoding == "UTF-16LE" {
                        u16::from_le_bytes(pair)
                    } else {
                        u16::from_be_bytes(pair)
                    }
                })
                .collect::<Vec<_>>();
            String::from_utf16(&units).map_err(|_| invalid_encoding(encoding))?
        }
        _ => {
            let s = from_utf8(
                crate::mac::transcode(bytes, encoding, "UTF-8")
                    .ok_or_else(|| invalid_encoding(encoding))?,
            )?;
            if crate::mac::transcode(s.as_bytes(), "UTF-8", encoding).as_deref() != Some(bytes) {
                return Err(invalid_encoding(encoding));
            }
            s
        }
    };
    if text.contains('\0') {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "Binary file"));
    }
    Ok(text)
}
/// Read a bounded prefix for the article list. A full document read (and any
/// legacy-encoding retry) is deliberately avoided when browsing a large folder.
pub(crate) fn preview_prefix(path: &Path) -> io::Result<String> {
    use std::io::Read;
    const LIMIT: usize = 4096;
    let mut bytes = Vec::new();
    fs::File::open(path)?
        .take((LIMIT + 1) as u64)
        .read_to_end(&mut bytes)?;
    let partial = bytes.len() > LIMIT;
    bytes.truncate(LIMIT);
    let encoding = if bytes.starts_with(&[0xff, 0xfe]) {
        "UTF-16LE"
    } else if bytes.starts_with(&[0xfe, 0xff]) {
        "UTF-16BE"
    } else {
        "UTF-8"
    };
    if partial
        && encoding == "UTF-8"
        && let Err(e) = std::str::from_utf8(&bytes)
        && e.error_len().is_none()
    {
        bytes.truncate(e.valid_up_to());
    }
    let result = decode_bytes(&bytes, encoding);
    if result.is_ok() {
        return result;
    }
    if encoding != "UTF-8" {
        return if partial {
            decode_bytes(&bytes[..bytes.len() - 2], encoding)
        } else {
            result
        };
    }
    if !bytes.contains(&0) {
        for name in ["GB18030", "Big5", "Shift_JIS", "EUC-KR", "windows-1252"] {
            for tail in 0..=if partial { 3 } else { 0 } {
                if let Ok(text) = decode_bytes(&bytes[..bytes.len() - tail], name) {
                    return Ok(text);
                }
            }
        }
    }
    result
}

pub(crate) fn read_version(
    file: &Path,
    version: &Path,
    token: u64,
    encoding: &str,
) -> io::Result<String> {
    let bytes = crate::mac::version_bytes(file, version, token)
        .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))?;
    let encoding = if bytes.starts_with(&[0xff, 0xfe]) {
        "UTF-16LE"
    } else if bytes.starts_with(&[0xfe, 0xff]) {
        "UTF-16BE"
    } else if bytes.starts_with(&[0xef, 0xbb, 0xbf]) {
        "UTF-8"
    } else {
        encoding
    };
    decode_bytes(&bytes, encoding).or_else(|_| decode_bytes(&bytes, "UTF-8"))
}
pub fn read_document(path: &Path, requested: Option<&str>) -> io::Result<(String, String)> {
    let bytes = fs::read(path)?;
    if let Some(name) = requested {
        return Ok((decode_bytes(&bytes, name)?, name.into()));
    }
    let encoding = if bytes.starts_with(&[0xff, 0xfe]) {
        "UTF-16LE"
    } else if bytes.starts_with(&[0xfe, 0xff]) {
        "UTF-16BE"
    } else {
        "UTF-8"
    };
    match decode_bytes(&bytes, encoding) {
        Ok(s) => Ok((s, encoding.to_owned())),
        Err(e) if encoding == "UTF-8" && !bytes.contains(&0) => {
            for name in ["GB18030", "Big5", "Shift_JIS", "EUC-KR", "windows-1252"] {
                if let Ok(text) = decode_bytes(&bytes, name) {
                    return Ok((text, name.into()));
                }
            }
            Err(e)
        }
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stale_expected_file_never_replaces_newer_data() {
        let dir =
            std::env::temp_dir().join(format!("milktown-stamp-{}-{}", std::process::id(), now()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("draft.md");
        fs::write(&path, "before").unwrap();
        let expected = stamp(&path);
        fs::write(&path, "external edit").unwrap();
        let error = atomic_replace(&path, b"mine", expected).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read_to_string(&path).unwrap(), "external edit");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        fs::remove_dir_all(dir).unwrap()
    }
}
