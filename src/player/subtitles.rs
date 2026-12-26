//! Time-aligned subtitles for the native player. Text goes directly to GPUI,
//! never through an attached web view. Ignore WebVTT CSS and cue positioning.
use crate::{
    mac,
    markdown::{attr, decode_attr, has_attr},
    storage,
};
use serde::Serialize;
use serde_json::json;
use std::{io::Read, path::Path};

const LIMIT: u64 = 2_000_000;

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize)]
pub struct Track {
    pub src: String,
    pub kind: String,
    pub label: String,
    pub lang: String,
    pub default: bool,
}
impl Track {
    pub(super) fn parse(tag: &str) -> Option<Self> {
        let mut src = decode_attr(attr(tag, "src")?.trim());
        if src.starts_with("//") {
            src.insert_str(0, "https:")
        }
        if src.is_empty() || src.contains(char::is_control) || src.contains('\\') {
            return None;
        }
        if let Ok(url) = url::Url::parse(&src)
            && !matches!(url.scheme(), "http" | "https" | "file")
        {
            return None;
        }
        let kind = attr(tag, "kind")
            .unwrap_or("subtitles")
            .trim()
            .to_ascii_lowercase();
        if !matches!(
            kind.as_str(),
            "subtitles" | "captions" | "descriptions" | "chapters" | "metadata"
        ) {
            return None;
        }
        let text = |key| decode_attr(attr(tag, key).unwrap_or("")).replace(char::is_control, " ");
        Some(Self {
            src,
            kind,
            label: text("label"),
            lang: text("srclang"),
            default: has_attr(tag, "default"),
        })
    }
    pub fn displayed(&self) -> bool {
        matches!(self.kind.as_str(), "subtitles" | "captions")
    }
    pub fn title(&self) -> &str {
        if !self.label.is_empty() {
            &self.label
        } else if !self.lang.is_empty() {
            &self.lang
        } else {
            self.src.rsplit('/').next().unwrap_or(&self.src)
        }
    }
}

fn timestamp(s: &str) -> Option<u64> {
    let (time, frac) = s.trim().rsplit_once(['.', ','])?;
    if frac.len() != 3 || !frac.bytes().all(|x| x.is_ascii_digit()) {
        return None;
    }
    let mut parts = time.rsplit(':');
    let component = |v: &str| -> Option<u64> {
        let n = v.parse::<u64>().ok()?;
        (v.len() == 2 && n < 60).then_some(n)
    };
    let sec = component(parts.next()?)?;
    let min = component(parts.next()?)?;
    let h = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    if parts.next().is_some() || h > 999999 {
        return None;
    }
    Some(((h * 60 + min) * 60 + sec) * 1000 + frac.parse::<u64>().ok()?)
}

fn plain(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some((prefix, tail)) = rest.split_once('<') {
        out.push_str(prefix);
        if let Some((name, next)) = tail.split_once('>') {
            if matches!(name.trim_end_matches('/'), "br" | "BR") {
                out.push('\n')
            }
            rest = next
        } else {
            out.push('<');
            rest = tail;
            break;
        }
    }
    out.push_str(rest);
    decode_attr(
        &out.trim()
            .replace("&nbsp;", " ")
            .replace("&lrm;", "\u{200e}")
            .replace("&rlm;", "\u{200f}"),
    )
}
struct Cue {
    start: u64,
    end: u64,
    // Prefix maximum end. A backwards scan for overlapping cues can stop
    // when even the longest preceding subtitle has disappeared.
    through: u64,
    text: String,
}
fn parse(s: &str) -> Vec<Cue> {
    let mut entries = vec![];
    let s = s
        .trim_start_matches('\u{feff}')
        .replace("\r\n", "\n")
        .replace('\r', "\n");
    let mut lines = s.lines().peekable();
    while let Some(line) = lines.next() {
        if line.trim().is_empty() {
            continue;
        }
        let mut body = lines.by_ref().take_while(|l| !l.trim().is_empty());
        if matches!(
            line.split_whitespace().next(),
            Some("WEBVTT" | "NOTE" | "STYLE" | "REGION")
        ) {
            body.for_each(drop);
            continue;
        }
        let timing = if line.contains("-->") {
            line
        } else {
            body.next().unwrap_or("")
        };
        let Some((start, end)) = timing
            .split_once("-->")
            .and_then(|(a, b)| Some((timestamp(a)?, timestamp(b.split_whitespace().next()?)?)))
        else {
            body.for_each(drop);
            continue;
        };
        let mut text = String::new();
        for l in body {
            if text.len() < 4096 {
                text.push_str(l);
                text.push('\n');
            }
        }
        if end > start && text.len() <= 8192 {
            let text = plain(&text);
            if !text.is_empty() {
                entries.push(Cue {
                    start,
                    end,
                    through: end,
                    text,
                })
            }
        }
    }
    entries.sort_by_key(|c| c.start);
    let mut max = 0;
    for c in &mut entries {
        max = max.max(c.end);
        c.through = max
    }
    entries
}

#[derive(Default)]
pub struct Captions {
    pub selected: Option<usize>,
    pub failed: bool,
    pending: Option<u64>,
    cues: Vec<Cue>,
    text: String,
    range: std::ops::Range<u64>,
}
impl Captions {
    fn load(&mut self, text: &str) {
        self.cues = parse(text);
        self.failed = self.cues.is_empty()
    }
    pub fn select(
        &mut self,
        tracks: &[Track],
        index: Option<usize>,
        doc: Option<&Path>,
        root: Option<&Path>,
        online: bool,
        time: f64,
    ) {
        *self = Self::default();
        let Some(track) = index.and_then(|i| tracks.get(i)).filter(|t| t.displayed()) else {
            return;
        };
        self.selected = index;
        self.failed = true;
        if url::Url::parse(&track.src).is_ok_and(|url| matches!(url.scheme(), "http" | "https")) {
            if online {
                self.failed = false;
                self.pending = Some(mac::start(
                    None,
                    "image",
                    json!({"url":track.src,"kind":"text-track"}),
                ));
            }
        } else if let Some(file) = storage::local_path(&track.src, doc, root)
            && file.extension().and_then(|e| e.to_str()).is_some_and(|e| {
                matches!(e.to_ascii_lowercase().as_str(), "vtt" | "webvtt" | "srt")
            })
            && file
                .metadata()
                .is_ok_and(|m| m.is_file() && m.len() <= LIMIT)
            && let Ok(f) = std::fs::File::open(file)
        {
            let mut text = String::new();
            if f.take(LIMIT + 1).read_to_string(&mut text).is_ok() && text.len() <= LIMIT as usize {
                self.load(&text);
                self.update(time);
            }
        }
    }
    pub fn text(&self) -> &str {
        &self.text
    }
    pub fn loading(&self) -> bool {
        self.pending.is_some()
    }
    pub fn update(&mut self, time: f64) {
        if let Some(result) = self.pending.and_then(mac::take) {
            self.pending = None;
            self.load(result["text"].as_str().unwrap_or(""));
        }
        let now = (time * 1000.).round() as u64;
        if self.cues.is_empty() || self.range.contains(&now) {
            return;
        }
        let stop = self.cues.partition_point(|c| c.start <= now);
        let mut next = self.cues.get(stop).map_or(u64::MAX, |c| c.start);
        let mut first = stop;
        while first > 0 && self.cues[first - 1].through > now {
            first -= 1
        }
        self.text.clear();
        for cue in &self.cues[first..stop] {
            if cue.end > now {
                if !self.text.is_empty() {
                    self.text.push('\n')
                }
                self.text.push_str(&cue.text);
                next = next.min(cue.end);
                if self.text.len() > 8192 {
                    break;
                }
            }
        }
        // A seek back across an end time must restore that older cue.
        self.range = now..next
    }
}
impl Drop for Captions {
    fn drop(&mut self) {
        if let Some(token) = self.pending {
            mac::forget(token)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn webvtt_identifiers_overlap_text_combining_and_backward_seek() {
        let mut active = Captions::default();
        active.load("\u{feff}WEBVTT example\r\n\r\nSTYLE\r\n::cue {color:red}\r\n\r\nNOTE comments\r\n00:00.000 --> 00:01.000\r\nignored\r\n\r\n\
          A\n00:00.000 --> 00:05.000 align:center\n<v announcer>雨 &amp; <b>风</b>\n🎬\n\n\
          2\n00:00:02.000 --> 00:00:02.100\né\n\n\
          00:00.700 --> 00:00.800\nB\n\n00:03.000 --> 00:03.900\nC\n\n\
          00:06.000 --> 00:03.000\nbad\n\n00:00.800 --> 00:65.000\ninvalid");
        assert_eq!(active.cues.len(), 4);
        for (time, expected) in [
            (0.699, "雨 & 风\n🎬"),
            (0.7, "雨 & 风\n🎬\nB"),
            (0.8, "雨 & 风\n🎬"),
            (2.01, "雨 & 风\n🎬\né"),
            (2.1, "雨 & 风\n🎬"),
            (3.2, "雨 & 风\n🎬\nC"),
            (5., ""),
            (0.714, "雨 & 风\n🎬\nB"),
        ] {
            active.update(time);
            assert_eq!(active.text(), expected, "at {time}")
        }
    }
    #[test]
    fn srt_zero_durations_and_errors() {
        let mut active = Captions::default();
        active.load("1\r00:00:00,100 --> 00:00:02,200\r第一行\r第二行\r\r2\r00:00:03,100 --> 00:00:03,100\rthird");
        assert_eq!(active.cues.len(), 1);
        active.update(0.1);
        assert_eq!(active.text(), "第一行\n第二行");
        active.update(2.2);
        assert_eq!(active.text(), "");
        for bad in [
            "",
            "99",
            ".....",
            "99999999999999999999:00:00.000",
            "1.7",
            "01:02:03.00004",
            "03:72.000",
        ] {
            assert_eq!(timestamp(bad), None)
        }
    }
    #[test]
    fn relative_tracks_encoded_paths_root_and_offline_switch() {
        use crate::player::Clip;
        let doc = Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/captions.md");
        let mut clip = Clip::parse(include_str!("../../fixtures/captions.md"), 0).unwrap();
        assert!(clip.tracks[0].default && !clip.tracks[1].default);
        assert_eq!(clip.tracks[0].lang, "zh");
        let mut captions = Captions::default();
        captions.select(&clip.tracks, Some(0), Some(&doc), None, false, 2.4);
        assert!(captions.text().starts_with("向后拖动"));
        clip.tracks[1].src = "/en.vtt#section".into();
        let base = doc.parent().unwrap().join("subtitles");
        captions.select(&clip.tracks, Some(1), Some(&doc), Some(&base), false, 0.3);
        assert_eq!(captions.text(), "The colors outside are changing.");
        captions.select(&clip.tracks, None, None, None, false, 0.);
        assert!(!captions.failed && captions.text().is_empty());
        clip.tracks[0].src = "https://example.invalid/track.vtt".into();
        captions.select(&clip.tracks, Some(0), None, None, false, 0.);
        assert!(captions.failed && !captions.loading());
    }
    #[test]
    fn track_attribute_boundary_comments_and_post_close() {
        let html = r#"<video controls title="A > B"><!-- <track src='hidden.vtt'> -->
        <source src="demo.mp4"><TRACK kind="captions" label="not default" src="en.vtt"><track src='bad:invalid'>
        <track src="zh.vtt" DEFAULT="default" label="甲 &amp; 乙"></video><track src="ignored.vtt">"#;
        let clip = crate::player::Clip::parse(html, 12).unwrap();
        assert_eq!(clip.title, "A > B");
        assert_eq!(clip.tracks.len(), 2);
        assert!(!clip.tracks[0].default);
        assert!(clip.tracks[1].default);
        assert_eq!(clip.tracks[1].title(), "甲 & 乙")
    }
}
