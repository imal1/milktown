use milktown::{
    editor::{Runtime, Start, launch, request_quit},
    mac,
    menus::{self, Command},
    settings::Prefs,
    storage,
};
use serde_json::json;
use std::{cell::RefCell, path::PathBuf, rc::Rc, time::Duration};
fn main() {
    let args: Vec<_> = std::env::args_os()
        .skip(1)
        .filter(|s| !s.to_string_lossy().starts_with("-psn_"))
        .map(PathBuf::from)
        .collect();
    let app = gpui_platform::application();
    let inbox = Rc::new(RefCell::new(args));
    let urls = inbox.clone();
    app.on_open_urls(move |items| {
        let mut queue = urls.borrow_mut();
        for s in items {
            if let Ok(url) = url::Url::parse(&s)
                && let Ok(p) = url.to_file_path()
            {
                queue.push(p)
            }
        }
    });
    app.on_reopen(|cx| {
        if cx.windows().is_empty() && cx.try_global::<Runtime>().is_some() {
            launch(cx, Start::Blank, 0)
        }
    });
    app.run(move |cx| {
        let prefs = Prefs::load(mac::call("locale", json!({})).as_bool().unwrap_or(false));
        cx.set_global(Runtime::new(prefs.clone(), false));
        milktown::editor::track_closed_windows(cx);
        mac::call("services-install", json!({}));
        menus::keys(cx);
        menus::idle(cx, &prefs);
        cx.on_action::<Command>(|action, cx| {
            if !cx.windows().is_empty() {
                return;
            }
            let action = action.target();
            let id = action.as_ref();
            match id {
                "quit" => request_quit(cx),
                "about" | "hide" | "hideothers" | "showall" => {
                    mac::call("cmd", json!({"cmd":id}));
                }
                "preferences" => launch(cx, Start::Settings, 0),
                "new" | "new-tab" | "new-window" => launch(cx, Start::Blank, 0),
                _ if id.starts_with("open:") => launch(cx, Start::Path(id[5..].into()), 0),
                "reopen" | "open" | "folder" | "clear_recent" | "import" | "quick" | "guide"
                | "reference" | "shortcuts" | "licenses" | "themes" | "check-update" => {
                    launch(cx, Start::Action(id.into()), 0)
                }
                _ => (),
            }
        });
        let mut launched = false;
        let mut opened = std::collections::HashSet::new();
        if prefs.on("recovery") {
            for (p, rec) in storage::recoveries() {
                if let Some(path) = &rec.path {
                    opened.insert(storage::canonical(path));
                }
                launch(cx, Start::Recovered(p, rec), 0);
                launched = true
            }
        }
        for path in inbox.take() {
            let path = storage::canonical(&path);
            if !opened.insert(path.clone()) {
                continue;
            }
            launch(cx, Start::external(path), 0);
            launched = true
        }
        if !milktown::editor::restore_session(cx, opened) && !launched {
            let item = milktown::editor::initial_path(&prefs);
            launch(cx, item.map_or(Start::Blank, Start::Path), 0)
        }
        cx.activate(true);
        cx.spawn(async move |app| {
            loop {
                app.background_executor()
                    .timer(Duration::from_millis(180))
                    .await;
                if mac::call("services-quit", json!({})) == true {
                    app.update(request_quit)
                }
                let queue = inbox.take();
                if !queue.is_empty() {
                    app.update(|cx| {
                        for path in queue {
                            launch(cx, Start::external(path), 0)
                        }
                    })
                }
                if let Some(items) = mac::call("services-take", json!({})).as_array() {
                    app.update(|cx| {
                        for text in items.iter().filter_map(serde_json::Value::as_str) {
                            launch(cx, Start::Text(text.to_owned()), 0)
                        }
                        cx.activate(true)
                    })
                }
            }
        })
        .detach()
    })
}
