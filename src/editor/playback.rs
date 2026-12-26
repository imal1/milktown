use super::*;
use crate::player::Player;

fn subtitles(b: &mut Brush, area: Rect, text: &str) {
    if text.is_empty() || area.w < 36. {
        return;
    }
    let size = (area.w / 32.).clamp(13., 22.);
    let height = (size * 1.35).ceil();
    let limit = (area.h * 0.55 / height).clamp(1., 6.) as usize;
    let mut lines = vec![];
    let font = gpui::font(crate::paint::SYSTEM);
    for original in text.lines() {
        let mut rest = original.trim();
        while !rest.is_empty() && lines.len() < limit {
            let shaped = b.line(rest, font.clone(), size, 0xffffff);
            let split = if f32::from(shaped.width()) > area.w - 24. {
                let end = shaped
                    .closest_index_for_x(px(area.w - 26.))
                    .max(rest.chars().next().unwrap().len_utf8());
                let chunk = rest.get(..end).unwrap_or(rest);
                chunk
                    .rfind(char::is_whitespace)
                    .filter(|i| *i > chunk.len() / 2)
                    .unwrap_or(chunk.len())
            } else {
                rest.len()
            };
            let value = rest[..split].trim();
            lines.push(value);
            rest = rest[split..].trim_start();
        }
        if lines.len() == limit {
            break;
        }
    }
    let mut y = area.bottom() - height * lines.len() as f32 - 9.;
    for value in lines {
        let line = b.line(value, font.clone(), size, 0xffffff);
        let w = f32::from(line.width()).min(area.w - 14.);
        let x = area.x + (area.w - w) / 2.;
        b.alpha(Rect::new(x - 5., y, w + 10., height), 0, 184);
        b.draw(&line, x, y, height);
        y += height
    }
}

fn clock(seconds: f64) -> String {
    let seconds = seconds as u64;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}
impl Editor {
    pub(super) fn playback(
        &mut self,
        action: &str,
        offset: usize,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((clip, _)) = self
            .page
            .clips
            .iter()
            .find(|(clip, _)| clip.offset == offset)
        else {
            return;
        };
        if clip.tag == "iframe" {
            let url = clip.url.clone();
            self.open_link(&url, w, cx);
            return;
        }
        let key = clip.key();
        if action == "play-cc" {
            if let Some(player) = self.player.as_ref().filter(|p| p.key == key) {
                let selected = player.captions.selected;
                let mut off = Choice::new(
                    &format!("play-track-off:{offset}"),
                    self.tr("Off", "关闭字幕"),
                    "",
                );
                off.checked = selected.is_none();
                let mut choices = vec![off, Choice::separator()];
                for (i, track) in clip
                    .tracks
                    .iter()
                    .enumerate()
                    .filter(|(_, t)| t.displayed())
                {
                    let mut row =
                        Choice::new(&format!("play-track-{i}:{offset}"), track.title(), "");
                    row.checked = selected == Some(i);
                    choices.push(row)
                }
                self.popup(choices, self.mouse)
            }
            return;
        }
        if let Some(player) = self
            .player
            .as_mut()
            .filter(|p| p.key == key && p.error.is_none())
        {
            if let Some(id) = action.strip_prefix("play-track-") {
                let path = self.file.path.as_deref();
                let root =
                    storage::image_root(self.doc.index.lines.iter().map(|l| l.raw.as_str()), path);
                player.captions.select(
                    &clip.tracks,
                    id.parse().ok(),
                    path,
                    root.as_deref(),
                    self.prefs.on("online"),
                    player.time,
                );
                return;
            }
            let id = format!("play-seek:{offset}");
            let frac = self
                .hits
                .iter()
                .find(|h| h.id == id)
                .map_or(0., |h| (self.mouse.0 - h.r.x) / h.r.w.max(1.));
            player.command(action, frac as f64);
            player.tick(w)
        } else if action == "play-toggle" {
            if let Some(old) = self.player.take() {
                old.release(w)
            }
            let base = storage::image_root(
                self.doc.index.lines.iter().map(|l| l.raw.as_str()),
                self.file.path.as_deref(),
            );
            self.player = Player::open(
                clip,
                self.file.path.as_deref(),
                base.as_deref(),
                self.prefs.on("online"),
                false,
            );
            if self.player.is_none() {
                self.notify(self.tr("Cannot open the media file", "无法打开媒体文件"))
            }
        }
    }
    pub(super) fn player_ui(&mut self, b: &mut Brush, dx: f32, dy: f32) {
        if let Some(player) = &self.player
            && !self.page.clips.iter().any(|(c, _)| c.key() == player.key)
            && let Some(p) = self.player.take()
        {
            p.release(b.w)
        }
        if self.page.clips.is_empty() {
            return;
        }
        let t = &self.theme;
        let unavailable = self.tr("Cannot load subtitles", "无法载入字幕");
        let loading = self.tr("Loading subtitles…", "正在载入字幕…");
        b.clip(self.view, |b| {
            for (clip, rect) in &self.page.clips {
                let r = rect.slide(dx, dy);
                if !r.intersects(self.view) {
                    continue;
                }
                let player = self.player.as_ref().filter(|p| p.key == clip.key());
                let video = clip.tag == "video";
                let fg = if video { 0xeaeaec } else { t.fg };
                let n = clip.offset;
                let mut hit = |r: Rect, id: &str| {
                    self.hits.push(Hit {
                        r,
                        id: format!("{id}:{n}"),
                    })
                };
                hit(r, "goto");
                let h = if video { 36. } else { r.h };
                let bar = Rect::new(r.x, r.bottom() - h, r.w, h);
                if video {
                    let surface = Rect::new(r.x, r.y, r.w, r.h - h);
                    if let Some(frame) = player.and_then(|p| p.frame.as_ref()) {
                        let size = frame.size(0);
                        let (iw, ih) = (size.width.0 as f32, size.height.0 as f32);
                        let scale = (surface.w / iw).min(surface.h / ih);
                        b.image(
                            Rect::new(
                                surface.x + (surface.w - iw * scale) * 0.5,
                                surface.y + (surface.h - ih * scale) * 0.5,
                                iw * scale,
                                ih * scale,
                            ),
                            frame.clone(),
                        )
                    } else {
                        b.icon(surface, "play.circle.fill", 43., 0xfafafa);
                        hit(
                            Rect::new(
                                surface.x + surface.w * 0.5 - 26.,
                                surface.y + surface.h * 0.5 - 26.,
                                52.,
                                52.,
                            ),
                            "play-toggle",
                        )
                    }
                    if let Some(p) = player {
                        let text = if p.captions.failed {
                            unavailable
                        } else if p.captions.loading() {
                            loading
                        } else {
                            p.captions.text()
                        };
                        subtitles(b, surface, text)
                    }
                }
                let button = Rect::new(bar.x + 3., bar.y, 34., h);
                let edit = Rect::new(bar.right() - 34., bar.y, 32., h);
                let running = player.is_some_and(|v| v.running);
                let open = clip.tag == "iframe";
                b.icon(
                    button,
                    if open {
                        "safari"
                    } else if running {
                        "pause.fill"
                    } else {
                        "play.fill"
                    },
                    14.,
                    fg,
                );
                hit(button, "play-toggle");
                b.icon(edit, "chevron.left.forwardslash.chevron.right", 14., fg);
                hit(edit, "goto");
                let content = Rect::new(
                    button.right() + 4.,
                    bar.y,
                    (edit.x - button.right() - 8.).max(1.),
                    h,
                );
                if let Some(p) = player {
                    if let Some(error) = &p.error {
                        b.label(content, error, 12., fg);
                        continue;
                    }
                    let mute = Rect::new(edit.x - 30., bar.y, 29., h);
                    b.icon(
                        mute,
                        if p.muted {
                            "speaker.slash.fill"
                        } else {
                            "speaker.wave.2.fill"
                        },
                        15.,
                        fg,
                    );
                    hit(mute, "play-mute");
                    let mut right = mute.x;
                    if video && clip.tracks.iter().any(|t| t.displayed()) {
                        let cc = Rect::new(right - 31., bar.y, 30., h);
                        b.icon(
                            cc,
                            if p.captions.selected.is_some() {
                                "captions.bubble.fill"
                            } else {
                                "captions.bubble"
                            },
                            17.,
                            fg,
                        );
                        hit(cc, "play-cc");
                        right = cc.x;
                    }
                    let time = if content.w > 214. {
                        format!("{} / {}", clock(p.time), clock(p.duration))
                    } else {
                        clock(p.time)
                    };
                    let label = Rect::new(
                        content.x,
                        content.y,
                        if content.w > 214. { 102. } else { 44. },
                        h,
                    );
                    b.label(label, &time, 11., fg);
                    let seek = Rect::new(
                        label.right() + 2.,
                        bar.y,
                        (right - label.right() - 10.).max(1.),
                        h,
                    );
                    let ratio = if p.duration > 0. {
                        (p.time / p.duration).clamp(0., 1.) as f32
                    } else {
                        0.
                    };
                    b.round(
                        Rect::new(seek.x, seek.y + h / 2. - 2., seek.w, 4.),
                        2.,
                        if video { 0x444449 } else { t.rule },
                    );
                    b.round(
                        Rect::new(seek.x, seek.y + h / 2. - 2., seek.w * ratio, 4.),
                        2.,
                        t.accent,
                    );
                    b.round(
                        Rect::new(seek.x + seek.w * ratio - 4., seek.y + h / 2. - 4., 8., 8.),
                        4.,
                        fg,
                    );
                    hit(seek, "play-seek")
                } else {
                    b.label(content, &clip.title, 12., if open { t.accent } else { fg });
                    if open {
                        hit(content, "play-toggle")
                    }
                }
            }
        })
    }
}
