use super::*;
use std::{collections::HashMap, sync::mpsc};

type Batch = Vec<(PathBuf, String)>;

#[derive(Default)]
pub(super) struct Previews {
    data: HashMap<PathBuf, String>,
    fresh: HashSet<PathBuf>,
    pending: Option<mpsc::Receiver<Batch>>,
}

fn summary(raw: &str) -> String {
    crate::export::plain(raw.trim_start_matches('\u{feff}'))
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .take(2)
        .map(|s| s.chars().take(256).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}

impl Previews {
    pub(super) fn invalidate(&mut self) {
        self.pending = None;
        self.fresh.clear();
    }
    pub(super) fn poll(&mut self) -> bool {
        let Some(receiver) = &self.pending else {
            return false;
        };
        match receiver.try_recv() {
            Ok(batch) => {
                self.pending = None;
                self.merge(batch);
                true
            }
            Err(mpsc::TryRecvError::Empty) => false,
            Err(mpsc::TryRecvError::Disconnected) => {
                self.pending = None;
                false
            }
        }
    }
    fn merge(&mut self, batch: Batch) {
        if self.data.len() > 128 {
            self.data.clear();
            self.fresh.clear();
        }
        for (path, detail) in batch {
            self.fresh.insert(path.clone());
            self.data.insert(path, detail);
        }
    }

    pub(super) fn draw(
        &self,
        b: &mut Brush,
        row: Rect,
        item: &SideEntry,
        title: u32,
        ink: u32,
        t: &Theme,
    ) {
        let width = row.right() - 33.;
        let mut face = gpui::font("Open Sans");
        face.weight = gpui::FontWeight::BOLD;
        let caption = Rect::new(24., row.y + 12.5, width, 21.);
        let name = item.text.as_str();
        let (stem, ext) = name
            .rfind('.')
            .filter(|p| *p > 0)
            .map_or((name, ""), |split| name.split_at(split));
        let advance = f32::from(b.line(stem, face.clone(), 14., title).width());
        b.label_face(caption, stem, 14., title, face, 0);
        if advance + 10. < width {
            b.label_face(
                Rect::new(caption.x + advance, caption.y, width - advance, caption.h),
                ext,
                14.,
                mix(ink, t.aside, 0.42),
                gpui::font("Open Sans"),
                0,
            );
        }
        let text = item
            .path
            .as_ref()
            .and_then(|p| self.data.get(p))
            .map(String::as_str)
            .unwrap_or("");
        let mut lines = text.lines();
        let first = lines.next().unwrap_or_default();
        let face = gpui::font("Avenir");
        let line = b.line(first, face.clone(), 13., ink);
        let pos = if f32::from(line.width()) > width {
            line.closest_index_for_x(px(width - 4.)).min(first.len())
        } else {
            first.len()
        };
        let (lead, tail) = first.split_at(pos);
        let second = if tail.is_empty() {
            lines.next().unwrap_or_default()
        } else {
            tail.trim_start()
        };
        for (n, s) in [lead, second].into_iter().enumerate() {
            b.label_face(
                Rect::new(24., row.y + 37.5 + n as f32 * 18., width, 18.),
                s,
                13.,
                ink,
                face.clone(),
                0,
            );
        }
        b.fill(
            Rect::new(0., row.bottom() - 1., row.right() + 6., 1.),
            mix(t.aside, t.fg, 0.053),
        );
    }
}

impl Editor {
    pub(super) fn request_previews(&mut self, w: &Window, cx: &App) {
        if self.side.previews.pending.is_some() {
            return;
        }
        let h = self.side.row_height();
        let start = ((self.side.scroll / h) as usize).saturating_sub(3);
        let count = (self.side.area.h / h).ceil() as usize + 7;
        // Only touch files in or near the viewport. Snapshot an open draft
        // without flattening the whole rope on the application thread.
        let work = self
            .side
            .items
            .iter()
            .skip(start)
            .take(count)
            .filter_map(|entry| entry.path.as_deref())
            .filter(|path| !self.side.previews.fresh.contains(*path) && storage::markdown(path))
            .map(|path| {
                let draft = if self.file.path.as_deref() == Some(path) {
                    Some(self.doc.snapshot())
                } else {
                    Self::other_document(path, w, cx)
                        .and_then(|handle| handle.read(cx).ok().map(|ed| ed.doc.snapshot()))
                };
                (path.to_path_buf(), draft)
            })
            .collect::<Vec<_>>();
        if work.is_empty() {
            return;
        }
        let load = move || {
            work.into_iter()
                .map(|(path, draft)| {
                    let raw = match draft {
                        Some(rope) => rope.slice(..rope.len_chars().min(4096)).to_string(),
                        None => storage::preview_prefix(&path).unwrap_or_default(),
                    };
                    (path, summary(&raw))
                })
                .collect::<Batch>()
        };
        if self.test {
            self.side.previews.merge(load());
        } else {
            let (tx, rx) = mpsc::channel();
            self.side.previews.pending = Some(rx);
            std::thread::spawn(move || {
                let _ = tx.send(load());
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn skip_front_matter_and_project_markdown() {
        assert_eq!(
            summary(
                "\u{feff}---\r\ntitle: 原稿\r\n---\r\n# **雨季**\r\n\r\n[江南](https://example.org/) 🍃\r\n结束"
            ),
            "雨季\n江南 🍃"
        );
        assert_eq!(summary("A very short note."), "A very short note.");
        assert_eq!(summary(""), "");
    }
    #[test]
    fn limited_prefix_stops_on_scalar_boundaries() -> std::io::Result<()> {
        let file = std::env::temp_dir().join(format!("mt-preview-{}.md", std::process::id()));
        for (enc, n) in [("UTF-8", 4093), ("UTF-16LE", 2046), ("UTF-16BE", 2046)] {
            let head = format!(
                "{}{}",
                "\u{feff}".repeat(usize::from(enc != "UTF-8")),
                "x".repeat(n)
            );
            std::fs::write(
                &file,
                storage::encode_text(&(head.clone() + "🐝 end"), enc)?,
            )?;
            assert_eq!(storage::preview_prefix(&file)?, head);
        }
        std::fs::remove_file(file)
    }
}
