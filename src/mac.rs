//! Thin ownership boundary for system services. All AppKit entry points run on the main thread.
use gpui::{RenderImage, Window};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use serde_json::{Value, json};
use std::{
    ffi::{CStr, CString, c_char, c_void},
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

#[repr(C)]
struct Bitmap {
    data: *mut u8,
    width: u32,
    height: u32,
}
#[repr(C)]
struct RawBytes {
    data: *mut u8,
    len: usize,
}
unsafe extern "C" {
    fn mt_adventor(index: u32, len: *mut usize) -> *const u8;
    fn mt_version_bytes(path: *const c_char, expected: *const c_char, token: u64) -> RawBytes;
    fn mt_transcode(data: *const u8, n: usize, src: *const c_char, dst: *const c_char) -> RawBytes;
    fn mt_call(name: *const c_char, arg: *const c_char, nsview: *mut c_void) -> *mut c_char;
    fn mt_submit(id: u64, name: *const c_char, arg: *const c_char, nsview: *mut c_void);
    fn mt_video_frame(id: u64) -> Bitmap;
    fn mt_bitmap(id: u64, symbol: *const c_char, color: u32, points: u32) -> Bitmap;
    fn free(data: *mut c_void);
}
fn view(win: Option<&Window>) -> *mut c_void {
    win.and_then(|w| HasWindowHandle::window_handle(w).ok())
        .and_then(|h| match h.as_raw() {
            RawWindowHandle::AppKit(a) => Some(a.ns_view.as_ptr()),
            _ => None,
        })
        .unwrap_or(std::ptr::null_mut())
}
fn string(s: &str) -> CString {
    CString::new(s).unwrap_or_default()
}
pub fn invoke(win: Option<&Window>, op: &str, body: Value) -> Value {
    let p = unsafe {
        mt_call(
            string(op).as_ptr(),
            string(&body.to_string()).as_ptr(),
            view(win),
        )
    };
    if p.is_null() {
        return Value::Null;
    }
    let result =
        unsafe { serde_json::from_slice(CStr::from_ptr(p).to_bytes()).unwrap_or(Value::Null) };
    unsafe { free(p.cast()) }
    result
}
pub fn call(op: &str, body: Value) -> Value {
    invoke(None, op, body)
}
pub fn start(win: Option<&Window>, op: &str, args: Value) -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    unsafe {
        mt_submit(
            id,
            string(op).as_ptr(),
            string(&args.to_string()).as_ptr(),
            view(win),
        )
    }
    id
}
pub fn forget(id: u64) {
    call("forget", json!({"id":id}));
}
pub fn take(id: u64) -> Option<Value> {
    let v = call("poll", json!({"id":id}));
    (!v.is_null()).then_some(v)
}
pub fn open(path: &Path) {
    call("open", json!({"path":path}));
}
pub fn browse(url: &str) -> bool {
    if matches!(
        url::Url::parse(url).as_ref().map(url::Url::scheme),
        Ok("https" | "http" | "mailto" | "tel")
    ) {
        call("open", json!({"url":url})).as_bool().unwrap_or(false)
    } else {
        false
    }
}
pub fn clipboard(s: &str, html: Option<&str>) {
    call("copy", json!({"text":s,"html":html}));
}
pub fn bitmap(id: u64, symbol: &str, color: u32, points: u32) -> Option<Arc<RenderImage>> {
    receive(unsafe { mt_bitmap(id, string(symbol).as_ptr(), color, points) })
}
pub fn video_frame(id: u64) -> Option<Arc<RenderImage>> {
    receive(unsafe { mt_video_frame(id) })
}
fn receive(b: Bitmap) -> Option<Arc<RenderImage>> {
    if b.data.is_null() {
        return None;
    }
    let size = b.width as usize * b.height as usize * 4;
    let data = unsafe { std::slice::from_raw_parts(b.data, size).to_vec() };
    unsafe { free(b.data.cast()) };
    Some(Arc::new(RenderImage::new(vec![image::Frame::new(
        image::RgbaImage::from_raw(b.width, b.height, data)?,
    )])))
}

pub fn resources() -> std::path::PathBuf {
    if let Some(p) = std::env::var_os("MILKTOWN_RESOURCES") {
        return p.into();
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(p) = exe.parent().and_then(Path::parent)
    {
        let resources = p.join("Resources");
        if resources.is_dir() {
            return resources;
        }
    }
    std::path::PathBuf::from("assets")
}

pub(crate) fn adventor(index: u32) -> Option<&'static [u8]> {
    let mut len = 0;
    // SAFETY: the bridge retains immutable NSData objects process-wide.
    let data = unsafe { mt_adventor(index, &mut len) };
    if data.is_null() || len == 0 {
        return None;
    }
    Some(unsafe { std::slice::from_raw_parts(data, len) })
}

pub fn version_bytes(path: &Path, expected: &Path, token: u64) -> Option<Vec<u8>> {
    let path = CString::new(path.to_str()?).ok()?;
    let expected = CString::new(expected.to_str()?).ok()?;
    // SAFETY: both strings remain valid until the synchronous coordinator
    // returns. The bridge copies to a fresh malloc allocation, even for EOF.
    let data = unsafe { mt_version_bytes(path.as_ptr(), expected.as_ptr(), token) };
    if data.data.is_null() {
        return None;
    }
    let bytes = unsafe { std::slice::from_raw_parts(data.data, data.len).to_vec() };
    unsafe { free(data.data.cast()) };
    Some(bytes)
}

pub fn transcode(bytes: &[u8], src: &str, dst: &str) -> Option<Vec<u8>> {
    let result = unsafe {
        mt_transcode(
            bytes.as_ptr(),
            bytes.len(),
            string(src).as_ptr(),
            string(dst).as_ptr(),
        )
    };
    if result.data.is_null() {
        return None;
    }
    let out = unsafe { std::slice::from_raw_parts(result.data, result.len).to_vec() };
    unsafe { free(result.data.cast()) };
    Some(out)
}

pub(crate) fn file_reference(path: &str, resolve: bool) -> Option<String> {
    let c = CString::new(path).ok()?;
    // SAFETY: the bridge copies the input and returns a separate NUL-terminated allocation.
    unsafe {
        let result = std::ptr::NonNull::new(mt_file_reference(c.as_ptr(), resolve))?;
        let s = CStr::from_ptr(result.as_ptr())
            .to_str()
            .ok()
            .map(str::to_owned);
        free(result.as_ptr().cast());
        s
    }
}
/// The immutable Foundation expression is kept on the worker that created it.
pub(crate) struct Expression(std::ptr::NonNull<c_void>);
unsafe extern "C" {
    fn mt_file_reference(value: *const c_char, resolve: bool) -> *mut c_char;
    fn mt_expression(
        pattern: *const c_char,
        regex: bool,
        words: bool,
        sensitive: bool,
    ) -> *mut c_void;
    fn mt_release_expression(pattern: *mut c_void);
    fn mt_enumerate_matches(
        pattern: *mut c_void,
        data: *const u8,
        n: usize,
        template: *const u8,
        template_len: usize,
        limit: usize,
        context: *mut c_void,
        visitor: extern "C" fn(*mut c_void, usize, usize, *const u8, usize),
    ) -> bool;
}

#[derive(Default)]
pub(crate) struct Found {
    pub ranges: Vec<std::ops::Range<usize>>,
    pub replacements: Vec<String>,
}
extern "C" fn collect_match(
    context: *mut c_void,
    start: usize,
    end: usize,
    sub: *const u8,
    len: usize,
) {
    // SAFETY: the enumerator calls back synchronously with exclusive access to
    // Found and a nullable UTF-8 byte span valid for this invocation only.
    let out = unsafe { &mut *context.cast::<Found>() };
    out.ranges.push(start..end);
    if !sub.is_null() {
        let bytes = unsafe { std::slice::from_raw_parts(sub, len) };
        out.replacements
            .push(String::from_utf8_lossy(bytes).into_owned());
    }
}
impl Expression {
    pub fn compile(pattern: &str, regex: bool, words: bool, case: bool) -> Option<Self> {
        let s = CString::new(pattern).ok()?;
        // SAFETY: Foundation copies the UTF-8 pattern, returning +1 or null.
        std::ptr::NonNull::new(unsafe { mt_expression(s.as_ptr(), regex, words, case) }).map(Self)
    }
    /// Discard all partial results on timeout. In particular, Replace All must
    /// never process just the prefix that happened to fit the time budget.
    pub fn matches(&self, text: &str, cap: usize, template: Option<&str>) -> Option<Found> {
        let mut out = Found::default();
        let (sub, len) = template.map_or((std::ptr::null(), 0), |s| (s.as_ptr(), s.len()));
        // SAFETY: the input spans and output vector live until enumeration returns.
        if !unsafe {
            mt_enumerate_matches(
                self.0.as_ptr(),
                text.as_ptr(),
                text.len(),
                sub,
                len,
                cap,
                std::ptr::from_mut(&mut out).cast(),
                collect_match,
            )
        } {
            return None;
        }
        if text.is_ascii() {
            return Some(out);
        }
        // Foundation's disjoint UTF-16 ranges are in ascending order. Scan UTF-8 once.
        let (mut units, mut at) = (0, 0);
        for r in &mut out.ranges {
            for p in [&mut r.start, &mut r.end] {
                while units < *p {
                    let ch = text[at..].chars().next()?;
                    units += ch.len_utf16();
                    at += ch.len_utf8();
                }
                if *p != units {
                    return None;
                }
                *p = at;
            }
        }
        Some(out)
    }
}
impl Drop for Expression {
    fn drop(&mut self) {
        // SAFETY: the wrapper uniquely owns the +1 reference from mt_expression.
        unsafe { mt_release_expression(self.0.as_ptr()) }
    }
}
