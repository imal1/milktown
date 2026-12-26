//! Deterministic, offscreen Metal rendering. Does not capture the user's display.
use gpui::{AppContext, HeadlessAppContext, px, size};
use milktown2::{
    editor::{Editor, Runtime, Start},
    mac, menus,
    settings::Prefs,
};
use serde_json::json;
use std::{path::PathBuf, sync::Arc};
fn main() -> anyhow::Result<()> {
    let mut args = std::env::args().skip(1);
    let dir = PathBuf::from(args.next().unwrap_or("target/previews".into()));
    std::fs::create_dir_all(&dir)?;
    let file = args.next().unwrap_or_else(|| "fixtures/writing.md".into());
    mac::call("initialize", json!({}));
    let mut cx = HeadlessAppContext::with_platform(
        gpui_platform::current_text_system(),
        Arc::new(()),
        gpui_platform::current_headless_renderer,
    );
    let mut prefs = Prefs::default();
    prefs.system_zh = true;
    prefs.set("follow", false);
    prefs.set(
        "toolbar",
        std::env::var("MILKTOWN_CAPTURE_TOOLBAR").as_deref() != Ok("0"),
    );
    if let Ok(width) = std::env::var("MILKTOWN_SIDEBAR") {
        prefs.set("sideWidth", width);
    }
    cx.update(|app| {
        app.set_global(Runtime::new(prefs, true));
        menus::keys(app);
    });
    let settings = file == "settings";
    let dimensions = std::env::var("MILKTOWN_SIZE")
        .ok()
        .and_then(|size| {
            let (width, height) = size.split_once('x')?;
            Some((width.parse::<f32>().ok()?, height.parse::<f32>().ok()?))
        })
        .unwrap_or(if settings {
            (720., 480.)
        } else {
            (1000., 780.)
        });
    let start = if file == "history-sample" {
        use std::io::Write;
        let root = PathBuf::from(
            std::env::var_os("MILKTOWN_HOME")
                .expect("use a temporary MILKTOWN_HOME for the version fixture"),
        );
        std::fs::create_dir_all(&root)?;
        let path = root.join(format!("history-{}.md", std::process::id()));
        let current = include_str!("../fixtures/writing.md");
        let old = current
            .replace("天还没亮，港口已经醒了。", "日出前的海面，只有薄薄一层雾。")
            .replace("从**一个问题**开始", "先从草稿开始")
            .replace("[x]", "[ ]");
        {
            let mut sample = std::fs::File::create_new(&path)?;
            sample.write_all(old.as_bytes())?;
        }
        for n in (0..7).rev() {
            std::fs::write(&path, format!("{old}\n\nRevision {n}"))?;
            anyhow::ensure!(
                mac::call("version", json!({"path":path})) == true,
                "The fixture needs a filesystem that supports NSFileVersion"
            );
        }
        std::fs::write(&path, current)?;
        Start::Path(path)
    } else if file == "blank" {
        Start::Blank
    } else if settings {
        Start::Settings
    } else if let Some(id) = file.strip_prefix("help:") {
        let mut p = Prefs::default();
        p.system_zh = !id.ends_with("-en");
        Start::Guide(milktown2::help::article(id.trim_end_matches("-en"), &p))
    } else {
        Start::Path(PathBuf::from(&file))
    };
    let handle = cx.open_window(size(px(dimensions.0), px(dimensions.1)), |w, app| {
        app.new(|cx| Editor::new(start, w, cx))
    })?;
    cx.run_until_parked();
    for step in args.chain(std::iter::once("final".to_string())) {
        if let Some(ms) = step.strip_prefix("wait:") {
            for _ in 0..ms.parse::<usize>()? / 25 {
                mac::call("pump", json!({"seconds":0.025}));
                handle.update(&mut cx, |ed, w, app| ed.tick(w, app))?;
                cx.run_until_parked();
            }
        } else if let Some((key, value)) =
            step.strip_prefix("shared:").and_then(|v| v.split_once(':'))
        {
            let mut next = handle.update(&mut cx, |ed, _, _| ed.prefs.clone())?;
            next.set(key, value);
            cx.update(|app| {
                let rt = app.global_mut::<Runtime>();
                rt.prefs = next;
                rt.generation += 1;
                app.refresh_windows()
            });
            cx.run_until_parked();
        } else if let Some(pixels) = step.strip_prefix("scroll:") {
            let dy = pixels.parse::<f32>()?;
            cx.update_window(handle.into(), |_, w, cx| {
                w.draw(cx).clear(cx);
                w.dispatch_event(
                    gpui::PlatformInput::Scroll(gpui::ScrollEvent {
                        position: gpui::point(px(dimensions.0 * 0.75), px(dimensions.1 * 0.5)),
                        delta: gpui::ScrollDelta::Pixels(gpui::point(px(0.), px(-dy))),
                        ..Default::default()
                    }),
                    cx,
                );
            })?;
            cx.run_until_parked();
        } else if let Some(bounds) = step.strip_prefix("select:") {
            let (a, b) = bounds.split_once("..").unwrap();
            let range = a.parse::<usize>()?..b.parse::<usize>()?;
            handle.update(&mut cx, |ed, _, app| {
                ed.doc.select(range);
                app.notify()
            })?;
            cx.run_until_parked();
        } else if let Some(coords) = step
            .strip_prefix("context:")
            .or_else(|| step.strip_prefix("click:"))
        {
            let button = if step.starts_with("context:") {
                gpui::MouseButton::Right
            } else {
                gpui::MouseButton::Left
            };
            let (x, y) = coords.split_once(',').unwrap();
            let position = gpui::point(px(x.parse()?), px(y.parse()?));
            cx.update_window(handle.into(), |_, w, app| {
                w.draw(app).clear(app);
                w.simulate_mouse_move(position, app);
                w.dispatch_event(
                    gpui::PlatformInput::MouseDown(gpui::MouseDownEvent {
                        position,
                        button,
                        click_count: 1,
                        ..Default::default()
                    }),
                    app,
                );
                w.dispatch_event(
                    gpui::PlatformInput::MouseUp(gpui::MouseUpEvent {
                        position,
                        button,
                        click_count: 1,
                        ..Default::default()
                    }),
                    app,
                );
            })?;
            cx.run_until_parked();
        } else if let Some(coords) = step.strip_prefix("mouse:") {
            let (x, y) = coords.split_once(',').unwrap();
            let pos = gpui::point(px(x.parse()?), px(y.parse()?));
            cx.update_window(handle.into(), |_, w, app| {
                w.draw(app).clear(app);
                w.simulate_mouse_move(pos, app);
            })?;
            cx.run_until_parked();
        } else if step == "final" || step.starts_with("save:") {
            let name = step.trim_start_matches("save:");
            cx.update_window(handle.into(), |_, w, app| w.draw(app).clear(app))?;
            let shot = cx.capture_screenshot(handle.into())?;
            shot.save(dir.join(format!("{name}.png")))?;
            let metrics=handle.update(&mut cx,|ed,_,_|{
                json!({"height":ed.page.height,"positions":ed.page.positions,"rows":ed.page.rows.iter().take(140).map(|row|json!([row.logical,row.rect.x,row.rect.y,row.rect.w,row.rect.h,row.projection.text])).collect::<Vec<_>>()})
            })?;
            std::fs::write(
                dir.join(format!("{name}.json")),
                serde_json::to_vec_pretty(&metrics)?,
            )?;
        } else {
            handle.update(&mut cx, |ed, w, app| {
                if let Some(s) = step.strip_prefix("type:") {
                    ed.commit(None, s, w, app)
                } else {
                    ed.command(&step, w, app)
                }
            })?;
            cx.run_until_parked();
        }
    }
    Ok(())
}
