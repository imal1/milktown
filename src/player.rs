//! Native media embedded by an HTML audio/video block. Source tags remain in
//! the document. The AV player is only created by an explicit play action.
mod subtitles;
use crate::{
    mac,
    markdown::{attr, decode_attr},
    media::hash,
    storage,
};
use gpui::{RenderImage, Window};
use serde_json::{Value, json};
use std::{path::Path, sync::Arc, time::Instant};
pub use subtitles::{Captions, Track};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Clip {
    pub tag: &'static str,
    pub url: String,
    pub title: String,
    pub poster: Option<String>,
    pub tracks: Vec<Track>,
    pub offset: usize,
}
// HTML allows a literal '>' in a quoted tag attribute. Do not scan
// commented-out source or caption tags as live media.
fn next_tag<'a>(rest: &mut &'a str) -> Option<&'a str> {
    loop {
        let raw = &rest[rest.find('<')?..];
        if raw.starts_with("<!--") {
            *rest = &raw[raw.find("-->")? + 3..];
            continue;
        }
        let mut quote = None;
        for (at, ch) in raw.char_indices() {
            if let Some(q) = quote {
                if ch == q {
                    quote = None
                }
            } else if matches!(ch, '\'' | '"') {
                quote = Some(ch)
            } else if ch == '>' {
                *rest = &raw[at + 1..];
                return Some(&raw[..=at]);
            }
        }
        return None;
    }
}
impl Clip {
    pub fn parse(src: &str, offset: usize) -> Option<Self> {
        let raw = src.trim();
        let lower = raw.to_ascii_lowercase();
        let tag = ["audio", "video", "iframe"].into_iter().find(|name| {
            lower
                .strip_prefix('<')
                .and_then(|s| s.strip_prefix(*name))
                .is_some_and(|s| s.starts_with(['>', ' ', '\t', '\n']))
        })?;
        let mut rest = raw;
        let open = next_tag(&mut rest)?;
        let mut value = attr(open, "src");
        let mut tracks = Vec::new();
        if tag != "iframe" && !open.ends_with("/>") {
            while let Some(child) = next_tag(&mut rest) {
                let name = child[1..]
                    .split([' ', '\t', '\n', '\r', '>'])
                    .next()
                    .unwrap_or("");
                if name
                    .strip_prefix('/')
                    .is_some_and(|n| n.eq_ignore_ascii_case(tag))
                {
                    break;
                }
                if name.eq_ignore_ascii_case("source") && value.is_none() {
                    value = attr(child, "src");
                } else if name.eq_ignore_ascii_case("track")
                    && let Some(track) = Track::parse(child)
                {
                    tracks.push(track)
                }
            }
        }
        let mut url = decode_attr(value?.trim());
        if url.starts_with("//") {
            url.insert_str(0, "https:")
        }
        if url.is_empty() || url.contains(char::is_control) {
            return None;
        }
        let title = attr(open, "title").map(decode_attr).unwrap_or_else(|| {
            if tag == "iframe" {
                url.clone()
            } else {
                url.rsplit('/').next().unwrap_or(&url).to_owned()
            }
        });
        Some(Self {
            tag,
            url,
            title,
            poster: attr(open, "poster").map(decode_attr),
            tracks,
            offset,
        })
    }
    pub fn file_type(path: &Path) -> Option<&'static str> {
        let ext = path.extension()?.to_str()?.to_ascii_lowercase();
        match ext.as_str() {
            "mp4" | "mov" | "m4v" | "webm" | "mpg" | "mpeg" | "avi" => Some("video"),
            "mp3" | "m4a" | "wav" | "aiff" | "aif" | "aac" | "ogg" | "flac" | "opus" => {
                Some("audio")
            }
            _ => None,
        }
    }
    pub fn key(&self) -> u64 {
        hash((self.tag, self.offset, &self.url, &self.tracks))
    }
}
pub struct Player {
    id: u64,
    pub key: u64,
    pub frame: Option<Arc<RenderImage>>,
    pub duration: f64,
    pub time: f64,
    pub muted: bool,
    pub running: bool,
    pub ready: bool,
    pub captions: Captions,
    pub error: Option<String>,
    last_action: Instant,
}
impl Player {
    pub fn open(
        clip: &Clip,
        doc: Option<&Path>,
        root: Option<&Path>,
        online: bool,
        mute: bool,
    ) -> Option<Self> {
        if !matches!(clip.tag, "video" | "audio") {
            return None;
        }
        let mut args = if clip.url.starts_with("https://") || clip.url.starts_with("http://") {
            if !online {
                return None;
            }
            json!({"url":clip.url})
        } else {
            let path = storage::local_path(&clip.url, doc, root)?;
            if !path.is_file() || Clip::file_type(&path).is_none() {
                return None;
            }
            json!({"path":path})
        };
        args["video"] = json!(clip.tag == "video");
        args["muted"] = json!(mute);
        let id = mac::call("play-open", args).as_u64()?;
        let mut captions = Captions::default();
        if clip.tag == "video" {
            let index = clip.tracks.iter().position(|t| t.default && t.displayed());
            captions.select(&clip.tracks, index, doc, root, online, 0.);
        }
        Some(Self {
            captions,
            id,
            key: clip.key(),
            frame: None,
            duration: 0.,
            time: 0.,
            muted: mute,
            running: true,
            ready: false,
            error: None,
            last_action: Instant::now(),
        })
    }
    pub fn playing(&self) -> bool {
        self.error.is_none()
            && (self.captions.loading()
                || self.running
                || self.last_action.elapsed().as_millis() < 750)
    }
    fn read(&mut self, value: Value) {
        self.duration = value["duration"].as_f64().unwrap_or(0.);
        self.time = value["time"].as_f64().unwrap_or(0.);
        self.captions.update(self.time);
        self.muted = value["muted"] == true;
        self.running = value["running"] == true;
        self.ready = value["ready"] == true;
        self.error = value["error"].as_str().map(str::to_owned);
    }
    pub fn command(&mut self, action: &str, fraction: f64) {
        self.last_action = Instant::now();
        let v = mac::call(
            action,
            json!({"id":self.id,"fraction":fraction.clamp(0.,1.)}),
        );
        self.read(v)
    }
    pub fn tick(&mut self, window: &mut Window) {
        let v = mac::call("play-state", json!({"id":self.id}));
        self.read(v);
        if let Some(frame) = mac::video_frame(self.id)
            && let Some(old) = self.frame.replace(frame)
        {
            let _ = window.drop_image(old);
        }
    }
    pub fn release(mut self, window: &mut Window) {
        if let Some(old) = self.frame.take() {
            let _ = window.drop_image(old);
        }
    }
}
impl Drop for Player {
    fn drop(&mut self) {
        mac::call("play-close", json!({"id":self.id}));
    }
}
