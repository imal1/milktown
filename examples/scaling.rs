//! Additional stress workloads for continuous paragraphs, tables and code.
//! Use a temporary MILKTOWN_HOME so the synthetic documents stay isolated.
use gpui::{AppContext, HeadlessAppContext, px, size};
use milktown2::{
    document::Document,
    editor::{Editor, Runtime, Start},
    mac, menus,
    settings::Prefs,
    table,
};
use serde_json::{Value, json};
use std::{sync::Arc, time::Instant};

fn work(case: &str) -> (String, usize) {
    let s = match case {
        "long" => "一段中文和 English text repeated for line wrapping. ".repeat(700),
        "rich" => "正在 **写作** <u>带标记</u> [link](x.md) H~2~O **em** :wave: ".repeat(300),
        "code" => format!(
            "```rust\n{}```\n",
            "fn f() { let n = 5; println!(\"{}\", n); }\n".repeat(1400)
        ),
        "table" => format!(
            "| A | B | C | D | E | F |\n|---|---|---|---|---|---|\n{}",
            "| ID | 任务 | 山 | 2026-10-12 | 18:01 | 55 |\n".repeat(1000)
        ),
        "blank" => table::template(1000, 100, "\n"),
        "sparse" => format!(
            "{}\n{}",
            table::template(1, 100, "\n"),
            "| 单列 |\n".repeat(1000)
        ),
        "tables" => format!(
            "{}\n\nEND",
            format!("{}\n\n", table::template(12, 10, "\n")).repeat(100)
        ),
        "fences" => format!("{}\n\nEND", "```js\nconst x = 23;\n```\n\n".repeat(300)),
        _ => panic!("unknown case"),
    };
    let p = match case {
        "long" | "rich" => s.floor_char_boundary(s.len() / 2),
        "tables" | "fences" => s.len(),
        "sparse" => {
            s[..s.floor_char_boundary(s.len() / 2)]
                .rfind("\n| ")
                .unwrap()
                + 3
        }
        "code" => s[..s.floor_char_boundary(s.len() / 2)]
            .rfind("let")
            .unwrap(),
        _ => s[..s.floor_char_boundary(s.len() / 2)].rfind('|').unwrap() + 2,
    };
    let caret = s.floor_char_boundary(p);
    (s, caret)
}

fn timed(mut f: impl FnMut()) -> f64 {
    let t = Instant::now();
    f();
    (t.elapsed().as_secs_f64() * 1e6).round() / 1e3
}

fn main() -> anyhow::Result<()> {
    mac::call("initialize", json!({}));
    let mut cx = HeadlessAppContext::with_platform(
        gpui_platform::current_text_system(),
        Arc::new(()),
        gpui_platform::current_headless_renderer,
    );
    let mut prefs = Prefs::default();
    prefs.set("follow", false);
    prefs.set("online", false);
    prefs.set("spell", false);
    cx.update(|app| {
        app.set_global(Runtime::new(prefs, true));
        menus::keys(app);
    });
    let handle = cx.open_window(size(px(1000.), px(780.)), |w, app| {
        app.new(|cx| Editor::new(Start::Blank, w, cx))
    })?;
    cx.run_until_parked();
    let mut args = std::env::args().skip(1);
    let path = args.next().unwrap_or("target/scaling.json".into());
    let mut cases = args.collect::<Vec<_>>();
    if cases.is_empty() {
        cases = [
            "table", "sparse", "blank", "tables", "code", "fences", "long", "rich",
        ]
        .into_iter()
        .map(str::to_string)
        .collect()
    }
    let mut report = json!({});
    for case in cases {
        let (text, p) = work(&case);
        let parse = timed(|| {
            std::hint::black_box(Document::new(&text));
        });
        let mut command = |id: &str| {
            if id == "wait-color" {
                let now = Instant::now();
                loop {
                    mac::call("pump", json!({"seconds":0.004}));
                    handle
                        .update(&mut cx, |ed, w, app| ed.tick(w, app))
                        .unwrap();
                    cx.run_until_parked();
                    cx.update_window(handle.into(), |_, w, app| w.draw(app).clear(app))
                        .unwrap();
                    let colored = handle
                        .update(&mut cx, |ed, _, _| {
                            ed.page
                                .rows
                                .iter()
                                .find(|r| r.range().contains(&p))
                                .is_some_and(|r| {
                                    r.projection
                                        .spans
                                        .iter()
                                        .any(|s| s.flags >= milktown2::markdown::TOKEN)
                                })
                        })
                        .unwrap();
                    if colored {
                        break;
                    }
                    assert!(
                        now.elapsed().as_secs() < 10,
                        "syntax highlighting did not settle"
                    );
                }
                return;
            }
            handle
                .update(&mut cx, |ed, w, app| match id {
                    "reset" => {
                        ed.doc = Document::new(&text);
                        ed.command(&format!("goto:{p}"), w, app);
                    }
                    "type" => ed.commit(None, "X", w, app),
                    _ => ed.command(id, w, app),
                })
                .unwrap();
            cx.run_until_parked();
            cx.update_window(handle.into(), |_, w, app| w.draw(app).clear(app))
                .unwrap()
        };
        let first = timed(|| command("reset"));
        let first_color = if case == "code" {
            Some(first + timed(|| command("wait-color")))
        } else {
            None
        };
        let mut run = |id: &str| {
            let mut t = [0.; 9];
            for v in &mut t {
                *v = timed(|| command(id));
            }
            t.sort_by(f64::total_cmp);
            json!({"p50":t[4],"max":t[8],"samples":t.len()})
        };
        let input = run("type");
        let motion = run("left");
        let settle = if case == "code" {
            Some(timed(|| command("wait-color")))
        } else {
            None
        };
        let metrics = handle.update(&mut cx, |ed, _, _| {
            (ed.page.rows.len(), ed.page.art.len(), ed.doc.len())
        })?;
        assert_eq!(metrics.2, text.len() + 9, "workload {case}");
        let row: Value = json!({"bytes":text.len(),"parse":parse,"initial":first,"first_color":first_color,"settle":settle,"input":input,"move":motion,"rows":metrics.0,"art":metrics.1});
        println!("{case} {row}");
        report[case] = row;
        std::fs::write(&path, serde_json::to_vec_pretty(&report)?)?;
    }
    Ok(())
}
