use crate::{
    mac,
    markdown::{Projection, Span, TOKEN},
    storage::local_path,
    theme::Theme,
};
use gpui::{RenderImage, Window};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    hash::{DefaultHasher, Hash, Hasher},
    path::Path,
    sync::Arc,
    time::Instant,
};

#[derive(Clone)]
pub enum Resource {
    Waiting,
    Ready {
        image: Arc<RenderImage>,
        width: f32,
        height: f32,
    },
    Error(String),
}
struct Request {
    key: u64,
    op: &'static str,
    data: Value,
}
struct CodeRequest {
    key: u64,
    text: String,
    lang: String,
}
#[derive(Default)]
pub struct Media {
    images: HashMap<u64, Resource>,
    remote_images: HashMap<String, u64>,
    resumed_images: HashMap<u64, u64>,
    pub(crate) resuming_writer: bool,
    snapshot_images: Option<HashMap<String, Resource>>,
    render_style: u64,
    physics: bool,
    scale: f32,
    used: HashSet<u64>,
    previous: HashSet<u64>,
    queue: VecDeque<Request>,
    running: Vec<(u64, u64, Instant)>,
    pub revision: u64,
    discard: Vec<Arc<RenderImage>>,
    syntax: HashMap<u64, Arc<Vec<Projection>>>,
    syntax_queue: VecDeque<CodeRequest>,
    syntax_job: Option<(CodeRequest, u64)>,
    recent_code: Option<(String, Arc<Vec<Projection>>)>,
    highlighted: HashSet<u64>,
}
pub fn hash(v: impl Hash) -> u64 {
    let mut h = DefaultHasher::new();
    v.hash(&mut h);
    h.finish()
}
impl Media {
    // Borrow ready bitmaps separately from this pane's own images. Retiring
    // a comparison must never evict the writer's textures or cancel its jobs.
    pub(crate) fn snapshot_images(&mut self, writer: &Media) {
        let mut ready = HashMap::new();
        for (url, key) in &writer.remote_images {
            if let Some(image @ Resource::Ready { .. }) = writer.images.get(key) {
                ready.insert(url.clone(), image.clone());
            }
        }
        self.snapshot_images = Some(ready);
    }
    #[allow(clippy::too_many_arguments)] // Each input is part of the media cache key.
    pub fn request(
        &mut self,
        kind: &str,
        data: &str,
        base: Option<&Path>,
        root: Option<&Path>,
        width: f32,
        t: &Theme,
        remote: bool,
    ) -> Resource {
        // Snapshot images decode at natural size. Resizing only changes
        // their painted bounds, unlike a newly laid out formula or diagram.
        let width = if self.snapshot_images.is_some() && kind == "image" {
            0
        } else {
            width.max(5.).round() as usize
        };
        let style = if kind == "image" {
            0
        } else {
            self.render_style
        };
        let mut key = hash((
            kind, data, base, root, width, &t.name, t.fg, t.bg, remote, style,
        ));
        let network =
            kind == "image" && (data.starts_with("http://") || data.starts_with("https://"));
        if network {
            if !remote || self.snapshot_images.is_some() {
                return self
                    .snapshot_images
                    .as_ref()
                    .and_then(|ready| ready.get(data))
                    .cloned()
                    .unwrap_or_else(|| Resource::Error("Remote images disabled".into()));
            }
            // Width and zoom can change during comparison. Link only the
            // returning layout to the writer's original bitmap or pending job.
            if let Some(current) = self.remote_images.get_mut(data) {
                if self.resuming_writer {
                    self.resumed_images.insert(key, *current);
                }
                if let Some(&old) = self.resumed_images.get(&key) {
                    key = old;
                }
                // A quick resize back can display an earlier cached image.
                *current = key;
            } else {
                self.remote_images.insert(data.to_owned(), key);
            }
        }
        self.used.insert(key);
        if let Some(r) = self.images.get(&key) {
            return r.clone();
        }
        let (op, args) = if kind == "image" {
            if network {
                ("image", json!({"url":data}))
            } else if let Some(path) = local_path(data, base, root) {
                ("image", json!({"path":path}))
            } else if data.starts_with("data:image/") {
                ("image", json!({"data":data}))
            } else {
                return Resource::Error("Image not found".into());
            }
        } else {
            (
                "render",
                json!({"kind":kind,"source":data,"width":width,"fg":format!("#{:06x}",t.fg),"bg":format!("#{:06x}",t.bg),"size":t.size*self.scale.max(0.5),"dark":t.dark,"css":t.css(),"physics":self.physics}),
            )
        };
        self.images.insert(key, Resource::Waiting);
        self.queue.push_back(Request {
            key,
            op,
            data: args,
        });
        Resource::Waiting
    }
    pub fn begin_pass(&mut self, t: &Theme, physics: bool, scale: f32) {
        if self.resuming_writer {
            self.resumed_images.clear();
        }
        self.physics = physics;
        self.scale = scale;
        self.render_style = hash((
            t.size.to_bits(),
            &t.custom_css,
            &t.diagram_css,
            physics,
            scale.to_bits(),
        ));
        std::mem::swap(&mut self.used, &mut self.previous);
        self.used.clear();
        self.highlighted.clear();
    }
    pub fn end_pass(&mut self) {
        // Retire edited versions of a large block after the layout pass.
        self.syntax.retain(|k, _| self.highlighted.contains(k));
        self.syntax_queue
            .retain(|task| self.highlighted.contains(&task.key));
        self.start_syntax();
        // Keep previews for one extra layout so crossing an inline expression
        // with the caret does not immediately invalidate its bitmap.
        self.images.retain(|key, r| {
            if self.used.contains(key) || self.previous.contains(key) {
                return true;
            }
            if let Resource::Ready { image, .. } = r {
                self.discard.push(image.clone())
            }
            false
        });
        self.remote_images
            .retain(|_, key| self.images.contains_key(key));
        self.resumed_images
            .retain(|_, key| self.images.contains_key(key));
        self.queue.retain(|q| self.images.contains_key(&q.key));
    }
    pub fn pending(&self) -> bool {
        !self.queue.is_empty() || !self.running.is_empty() || self.syntax_pending()
    }
    pub fn tick(&mut self, w: &mut Window) -> bool {
        for im in self.discard.drain(..) {
            let _ = w.drop_image(im);
        }
        let mut changed = self.take_syntax();
        for i in (0..self.running.len()).rev() {
            let (key, job, time) = self.running[i];
            let result = match mac::take(job) {
                Some(v) => v,
                None if time.elapsed().as_secs() > 35 => {
                    mac::forget(job);
                    json!({"error":"Timeout"})
                }
                None => continue,
            };
            self.running.swap_remove(i);
            let resource = if let Some(im) = mac::bitmap(job, "", 0, 0) {
                Resource::Ready {
                    image: im,
                    width: result["width"].as_f64().unwrap_or(20.) as f32,
                    height: result["height"].as_f64().unwrap_or(20.) as f32,
                }
            } else {
                Resource::Error(result["error"].as_str().unwrap_or("Cannot display").into())
            };
            if let Some(slot) = self.images.get_mut(&key) {
                *slot = resource;
                changed = true;
            }
        }
        while self.running.len() < 3 {
            let Some(r) = self.queue.pop_front() else {
                break;
            };
            let id = mac::start(None, r.op, r.data);
            self.running.push((r.key, id, Instant::now()))
        }
        if changed {
            self.revision += 1
        }
        changed
    }
    pub fn clear(&mut self) {
        for (_, r) in self.images.drain() {
            if let Resource::Ready { image, .. } = r {
                self.discard.push(image)
            }
        }
        self.remote_images.clear();
        self.resumed_images.clear();
        self.used.clear();
        self.previous.clear();
        self.queue.clear();
        for (_, job, _) in self.running.drain(..) {
            mac::forget(job);
        }
        self.revision += 1;
        self.syntax_queue.clear();
        self.syntax.clear();
        self.recent_code = None;
        if let Some((_, id)) = self.syntax_job.take() {
            mac::forget(id)
        }
    }
    pub(crate) fn syntax_pending(&self) -> bool {
        self.syntax_job.is_some() || !self.syntax_queue.is_empty()
    }
    fn start_syntax(&mut self) {
        if self.syntax_job.is_none()
            && let Some(task) = self.syntax_queue.pop_front()
        {
            let job = mac::start(
                None,
                "highlight",
                json!({"lang":task.lang,"text":task.text}),
            );
            self.syntax_job = Some((task, job))
        }
    }
    fn take_syntax(&mut self) -> bool {
        let Some((_, id)) = self.syntax_job.as_ref() else {
            return false;
        };
        let Some(reply) = mac::take(*id) else {
            return false;
        };
        let (task, _) = self.syntax_job.take().unwrap();
        self.start_syntax();
        if !self.highlighted.contains(&task.key) {
            return false;
        }
        let rows = Arc::new(Self::highlighted_rows(&task.text, &reply["colors"]));
        self.recent_code = Some((task.lang, rows.clone()));
        self.syntax.insert(task.key, rows);
        true
    }
    /// Small blocks color immediately. For longer sources, paint changed
    /// lines literally while the serial lexer checks the complete block.
    /// Lexer output can only assign colors, never supply editable text.
    pub fn highlight(&mut self, src: &str, lang: &str) -> Arc<Vec<Projection>> {
        let key = hash((src, lang));
        self.highlighted.insert(key);
        self.syntax
            .entry(key)
            .or_insert_with(|| {
                if lang.is_empty() || src.len() > 2_000_000 {
                    return Arc::new(Self::highlighted_rows(src, &Value::Null));
                }
                if src.len() < 8192 {
                    let data = mac::call("highlight", json!({"text":src,"lang":lang}));
                    return Arc::new(Self::highlighted_rows(src, &data));
                }
                if !self
                    .syntax_job
                    .as_ref()
                    .is_some_and(|(task, _)| task.key == key)
                {
                    self.syntax_queue.push_back(CodeRequest {
                        key,
                        text: src.into(),
                        lang: lang.into(),
                    });
                }
                let previous = self
                    .recent_code
                    .as_ref()
                    .filter(|(language, _)| language == lang);
                Arc::new(
                    src.split('\n')
                        .enumerate()
                        .map(|(n, text)| {
                            if let Some((_, rows)) = previous
                                && let Some(row) = rows.get(n)
                                && row.text == text
                            {
                                return row.clone();
                            }
                            Projection::raw(text, 0..text.len(), 0)
                        })
                        .collect(),
                )
            })
            .clone()
    }
    fn highlighted_rows(src: &str, tokens: &Value) -> Vec<Projection> {
        let Some(colors) = tokens.as_str().map(str::as_bytes).filter(|v| {
            v.len() == src.encode_utf16().count() && v.iter().all(|b| matches!(b, b'0'..=b'8'))
        }) else {
            return src
                .split('\n')
                .map(|s| Projection::raw(s, 0..s.len(), 0))
                .collect();
        };
        let mut utf16 = 0;
        src.split('\n')
            .map(|text| {
                let mut row = Projection {
                    text: text.into(),
                    range: 0..text.len(),
                    ..Default::default()
                };
                let mut previous = None;
                for (i, c) in text.char_indices() {
                    let flags = u32::from(colors[utf16] - b'0') * TOKEN;
                    if previous != Some(flags) {
                        if let Some(last) = row.spans.last_mut() {
                            last.src.end = i;
                            last.show.end = i;
                        }
                        row.spans.push(Span {
                            src: i..text.len(),
                            show: i..text.len(),
                            flags,
                        });
                        previous = Some(flags)
                    }
                    utf16 += c.len_utf16();
                }
                utf16 += 1;
                row
            })
            .collect()
    }
}

impl Drop for Media {
    fn drop(&mut self) {
        if let Some((_, id)) = self.syntax_job.take() {
            mac::forget(id)
        }
        for (_, job, _) in self.running.drain(..) {
            mac::forget(job)
        }
    }
}
