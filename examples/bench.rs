//! A deterministic workload in a real GPUI window backed by an offscreen Metal surface.
//! Window setup and any disk I/O are outside the keystroke samples.
use gpui::{AppContext, HeadlessAppContext, px, size};
use milktown2::{
    document::Document,
    editor::{Editor, Runtime, Start},
    mac, menus,
    settings::Prefs,
};
use serde_json::{Value, json};
use std::{path::PathBuf, sync::Arc, time::Instant};

fn measure(samples: usize, mut job: impl FnMut()) -> Value {
    let mut ms = Vec::with_capacity(samples);
    for _ in 0..samples {
        let start = Instant::now();
        job();
        ms.push((start.elapsed().as_secs_f64() * 1_000_000.).round() / 1_000.);
    }
    ms.sort_by(f64::total_cmp);
    json!({"samples":samples,"p50":ms[samples/2],"p95":ms[(samples*95).div_ceil(100)-1],"max":ms[samples-1]})
}

fn main() -> anyhow::Result<()> {
    let mut args = std::env::args().skip(1);
    let output = PathBuf::from(args.next().unwrap_or("target/bench.json".into()));
    let blocks = args.next().as_deref().unwrap_or("1250").parse::<usize>()?;
    let mut md = String::new();
    for i in 0..blocks {
        md.push_str(&format!("## 手稿 {i} · Chapter {}\n\n写作时保持专注。群山起伏、草木新绿，**段落 {i}** 记录了傍晚的风和溪流。 A short *English* sentence with a [link](#section-{i}) and inline `code`.\n\n- Item {i}\n- [ ] Verify {i}\n\n",i+1))
    }
    let mut report = json!({"unit":"ms","bytes":md.len(),"lines":md.lines().count()+1,"blocks":blocks,"build":if cfg!(debug_assertions){"debug"}else{"release"}});
    let start = Instant::now();
    let mut doc = Document::new(&md);
    report["parse"] = json!(start.elapsed().as_secs_f64() * 1000.);
    doc.to(doc.line_bounds(doc.lines() / 2).start, false);
    report["edit"] = measure(100, || doc.input(None, "林"));
    mac::call("initialize", json!({}));
    let mut cx = HeadlessAppContext::with_platform(
        gpui_platform::current_text_system(),
        Arc::new(()),
        gpui_platform::current_headless_renderer,
    );
    let mut prefs = Prefs::default();
    prefs.system_zh = true;
    prefs.set("follow", false);
    prefs.set("online", false);
    cx.update(|app| {
        app.set_global(Runtime::new(prefs, true));
        menus::keys(app);
    });
    let first = Instant::now();
    let handle = cx.open_window(size(px(1000.), px(780.)), |w, app| {
        app.new(|cx| Editor::new(Start::Text(md), w, cx))
    })?;
    cx.run_until_parked();
    cx.update_window(handle.into(), |_, w, app| w.draw(app).clear(app))?;
    report["first_frame"] = json!(first.elapsed().as_secs_f64() * 1000.);
    let middle = handle.update(&mut cx, |ed, _, _| {
        ed.doc.line_bounds((blocks / 2) * 7 + 2).start + 6
    })?;
    let mut action = |id: &str| {
        handle
            .update(&mut cx, |ed, w, app| {
                if id == "type" {
                    ed.commit(None, "杉", w, app)
                } else {
                    ed.command(id, w, app)
                }
            })
            .unwrap();
        cx.run_until_parked();
        cx.update_window(handle.into(), |_, w, app| w.draw(app).clear(app))
            .unwrap();
    };
    action(&format!("goto:{middle}"));
    action("type");
    report["input"] = measure(32, || action("type"));
    report["move"] = measure(32, || action("left"));
    action("source");
    report["source_input"] = measure(32, || action("type"));
    action("source");
    action("outline");
    report["outline_input"] = measure(32, || action("type"));
    println!("{}", serde_json::to_string_pretty(&report)?);
    std::fs::write(output, serde_json::to_vec_pretty(&report)?)?;
    Ok(())
}
