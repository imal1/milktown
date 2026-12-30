//! Traverse the actual NSMenu constructed by gpui-fast, including nested
//! command groups. Never enumerate system service providers or recent paths.
use super::*;
use objc2::{MainThreadMarker, rc::Retained};
use objc2_app_kit::{NSApplication, NSMenu, NSMenuItem};
use serde_json::Value;

fn item(menu: &NSMenu, title: &str) -> Option<Retained<NSMenuItem>> {
    (0..menu.numberOfItems())
        .filter_map(|i| menu.itemAtIndex(i))
        .find(|child| child.title().to_string() == title)
}

fn equivalent(binding: &str) -> (&str, usize) {
    let mut rest = binding;
    let mut mask = 0;
    while let Some((name, key)) = rest.split_once('-') {
        mask |= match name {
            "cmd" => 1 << 20,
            "ctrl" => 1 << 18,
            "alt" => 1 << 19,
            "shift" => 1 << 17,
            _ => break,
        };
        rest = key;
    }
    let key = match rest {
        "left" => "\u{f702}",
        "right" => "\u{f703}",
        "up" => "\u{f700}",
        "down" => "\u{f701}",
        "f8" => "\u{f70b}",
        "f9" => "\u{f70c}",
        "backspace" => "\u{8}",
        "enter" => "\r",
        "tab" => "\t",
        "space" => " ",
        key => key,
    };
    (key, mask)
}

fn scan(
    menu: &NSMenu,
    entries: &[menus::Entry],
    prefs: &Prefs,
    rows: &mut Vec<Value>,
) -> anyhow::Result<()> {
    for entry in entries.iter().filter(|i| i.id != "-") {
        let name = entry.title(prefs);
        // AppKit rewrites the standard Preferences item to Settings on newer macOS.
        let found = item(menu, name).or_else(|| {
            (entry.id == "preferences" && !prefs.zh())
                .then(|| item(menu, "Settings…"))
                .flatten()
        });
        let Some(child) = found else {
            rows.push(json!({"command":entry.id,"label":name,"missing":true}));
            continue;
        };
        if let Some(items) = menus::submenu(entry.id) {
            let submenu = child
                .submenu()
                .with_context(|| format!("no submenu {name}"))?;
            scan(&submenu, items, prefs, rows)?;
        }
        let key = child.keyEquivalent().to_string();
        let mask = child.keyEquivalentModifierMask().bits() & (15 << 17);
        let (expected, flags) = equivalent(entry.key);
        let matches = expected == key && (expected.is_empty() || mask == flags);
        rows.push(json!({"command":entry.id,"label":name,"nativeTitle":child.title().to_string(),"binding":entry.key,"key":key,"mask":mask,"matches":matches}));
    }
    Ok(())
}

pub fn probe(cx: &mut App, dir: &std::path::Path) -> anyhow::Result<()> {
    let app =
        NSApplication::sharedApplication(MainThreadMarker::new().context("AppKit main thread")?);
    let mut all = serde_json::Map::new();
    for locale in ["简体中文", "English"] {
        let mut prefs = Prefs::default();
        prefs.set("locale", locale);
        menus::install(cx, &prefs, &[], &[]);
        let bar = app.mainMenu().context("missing NSMenu")?;
        let mut rows = Vec::new();
        for (i, (en, zh, entries)) in menus::MAIN.iter().enumerate() {
            let title = prefs.tr(en, zh);
            let top = if i == 0 {
                bar.itemAtIndex(0)
            } else {
                item(&bar, title)
            };
            let menu = top
                .and_then(|item| item.submenu())
                .with_context(|| format!("missing group {title}"))?;
            scan(&menu, entries, &prefs, &mut rows)?;
        }
        let different: Vec<_> = rows.iter().filter(|r| r["matches"] != true).collect();
        println!(
            "AppKit {locale} checked {} rows, {} differences",
            rows.len(),
            different.len()
        );
        for row in different.iter().take(12) {
            println!("{row}");
        }
        ensure!(different.is_empty(), "{locale} menu mismatch");
        ensure!(
            rows.iter().filter(|r| r["binding"] != "").count()
                == menus::all().filter(|e| !e.key.is_empty()).count(),
            "incomplete binding tree"
        );
        verify_states(cx, &app, &prefs)?;
        verify_reuse(cx, &app, &prefs, dir)?;
        verify_export_menu(cx, &app, &prefs)?;
        let services = mac::call("services-registered", json!({}));
        ensure!(
            services == true,
            "{locale} services menu is detached {services}"
        );
        all.insert(locale.into(), Value::Array(rows));
    }
    fs::write(dir.join("menus.json"), serde_json::to_vec_pretty(&all)?)?;
    Ok(())
}

fn verify_export_menu(cx: &App, app: &NSApplication, prefs: &Prefs) -> anyhow::Result<()> {
    use milktown::export::profiles;
    let mut edited = prefs.clone();
    let names = |p: &Prefs| -> anyhow::Result<Vec<String>> {
        menus::install(cx, p, &[], &[]);
        let bar = app.mainMenu().context("missing menu bar")?;
        let files = item(&bar, p.tr("File", "文件")).unwrap().submenu().unwrap();
        let exports = item(&files, menus::lookup("export").unwrap().title(p))
            .unwrap()
            .submenu()
            .unwrap();
        Ok((0..exports.numberOfItems())
            .map(|i| exports.itemAtIndex(i).unwrap().title().to_string())
            .collect())
    };
    let original = names(prefs)?;
    let id = profiles::rename_or_add(&mut edited, None, "pdf", "读者校样").unwrap();
    let added = names(&edited)?;
    let i = added
        .iter()
        .position(|name| name == "读者校样")
        .context("new PDF preset not found")?;
    ensure!(added.len() == original.len() + 1 && i > 4);
    profiles::rename_or_add(&mut edited, Some(&id), "", "Reader’s proof").unwrap();
    profiles::modify(&mut edited, &id, "up").unwrap();
    let changed = names(&edited)?;
    ensure!(changed[i - 1] == "Reader’s proof" && changed[i] == original[i - 1]);
    profiles::modify(&mut edited, &id, "remove").unwrap();
    ensure!(names(&edited)? == original);
    ensure!(names(prefs)? == original);
    Ok(())
}

fn verify_states(cx: &mut App, app: &NSApplication, prefs: &Prefs) -> anyhow::Result<()> {
    menus::update(
        cx,
        prefs,
        &["source", "toolbar", "sidebar", "h2"],
        &["save", "cut", "image-html"],
    );
    let bar = app.mainMenu().unwrap();
    let group = |en: &str, zh: &str| item(&bar, prefs.tr(en, zh)).unwrap().submenu().unwrap();
    let view = group("View", "显示");
    let files = group("File", "文件");
    ensure!(
        !files.autoenablesItems(),
        "generic command validator overwrites disabled flags"
    );
    files.update();
    for (en, zh) in [
        ("Exit Source Code Mode", "退出源代码模式"),
        ("Hide Toolbar", "隐藏工具栏"),
        ("Hide Sidebar", "隐藏侧边栏"),
    ] {
        ensure!(
            item(&view, prefs.tr(en, zh)).is_some(),
            "menu state missing {en}"
        );
    }
    let heading = menus::lookup("h2").unwrap().title(prefs);
    ensure!(
        item(&group("Paragraph", "段落"), heading).unwrap().state() != 0,
        "no heading state"
    );
    let save = menus::lookup("save").unwrap().title(prefs);
    ensure!(
        !item(&group("File", "文件"), save).unwrap().isEnabled(),
        "save not disabled"
    );
    let format = group("Format", "格式");
    let images = item(&format, menus::lookup("image-menu").unwrap().title(prefs))
        .unwrap()
        .submenu()
        .unwrap();
    let syntax = item(&images, menus::lookup("syntax-menu").unwrap().title(prefs))
        .unwrap()
        .submenu()
        .unwrap();
    ensure!(
        !item(&syntax, menus::lookup("image-html").unwrap().title(prefs))
            .unwrap()
            .isEnabled(),
        "image format not disabled"
    );
    menus::install(cx, prefs, &[], &[]);
    Ok(())
}

pub fn invoke_heading() -> anyhow::Result<()> {
    let app = NSApplication::sharedApplication(MainThreadMarker::new().unwrap());
    let bar = app.mainMenu().unwrap();
    let menu = item(&bar, "Paragraph")
        .or_else(|| item(&bar, "段落"))
        .unwrap()
        .submenu()
        .unwrap();
    let h2 = menus::lookup("h2").unwrap();
    let index = (0..menu.numberOfItems())
        .find(|n| {
            menu.itemAtIndex(*n).is_some_and(|i| {
                let t = i.title().to_string();
                t == h2.en || t == h2.zh
            })
        })
        .context("heading command missing")?;
    let item = menu.itemAtIndex(index).unwrap();
    ensure!(item.isEnabled(), "NSMenu heading disabled");
    menu.performActionForItemAtIndex(index);
    Ok(())
}

fn verify_reuse(
    cx: &mut App,
    app: &NSApplication,
    prefs: &Prefs,
    dir: &std::path::Path,
) -> anyhow::Result<()> {
    use milktown::storage;
    let bar = app.mainMenu().unwrap();
    let group = |en: &str, zh: &str| item(&bar, prefs.tr(en, zh)).unwrap().submenu().unwrap();
    let files = group("File", "文件");
    let recent = item(&files, menus::lookup("recent").unwrap().title(prefs))
        .unwrap()
        .submenu()
        .unwrap();
    let heading = item(
        &group("Paragraph", "段落"),
        menus::lookup("h2").unwrap().title(prefs),
    )
    .unwrap();
    let tag = heading.tag();
    let themes = group("Themes", "主题");
    let night = item(&themes, "Night").unwrap();
    let initial = storage::recent();
    let recent_id = menus::Command::from("recent-slot:0");
    for n in 0..100 {
        let on = n % 2 == 0;
        let checked: &[&str] = if on {
            &["h2", "Night"]
        } else {
            &["h1", "Gothic"]
        };
        let disabled: &[&str] = if on { &["save", "table-menu"] } else { &[] };
        menus::update(cx, prefs, checked, disabled);
        if n % 10 == 0 {
            let path = dir.join(format!("第 {n} 篇.md"));
            storage::remember(&path, true);
            menus::install(cx, prefs, checked, disabled);
            ensure!(
                recent_id.target() == format!("open:{}", path.display()),
                "stale Open Recent command"
            );
            let first = recent.itemAtIndex(0).unwrap();
            ensure!(
                first.isEnabled()
                    && !first.isHidden()
                    && first.title().to_string() == storage::name(&path),
                "wrong recent title"
            );
        }
        ensure!(
            std::ptr::eq(&*app.mainMenu().unwrap(), &*bar) && heading.tag() == tag,
            "registered new menu actions"
        );
        ensure!(
            (heading.state() != 0) == on && (night.state() != 0) == on,
            "stale heading or theme"
        );
        ensure!(
            item(&files, menus::lookup("save").unwrap().title(prefs))
                .unwrap()
                .isEnabled()
                != on,
            "stale Save status"
        );
    }
    storage::clear_recent(false)?;
    menus::install(cx, prefs, &[], &[]);
    ensure!(
        recent_id.target() == "noop"
            && !recent.itemAtIndex(0).unwrap().isEnabled()
            && recent.itemAtIndex(1).unwrap().isHidden(),
        "Open Recent retained a cleared file"
    );
    for path in initial.iter().rev() {
        storage::remember(path, true);
    }
    menus::install(cx, prefs, &[], &[]);
    Ok(())
}

pub fn verify_idle(prefs: &Prefs) -> anyhow::Result<()> {
    let app = NSApplication::sharedApplication(MainThreadMarker::new().unwrap());
    let bar = app.mainMenu().unwrap();
    let file = item(&bar, prefs.tr("File", "文件"))
        .unwrap()
        .submenu()
        .unwrap();
    file.update();
    for (id, enabled) in [
        ("save", false),
        ("save-as", false),
        ("open", true),
        ("new", true),
        ("recent", true),
    ] {
        let action = item(&file, menus::lookup(id).unwrap().title(prefs)).unwrap();
        ensure!(
            action.isEnabled() == enabled,
            "wrong windowless state for {id}"
        );
    }
    let themes = item(&bar, prefs.tr("Themes", "主题"))
        .unwrap()
        .submenu()
        .unwrap();
    ensure!(
        !item(&themes, "Night").unwrap().isEnabled(),
        "theme without a window"
    );
    Ok(())
}

pub fn verify_user_shortcuts(app: &mut AsyncApp, doc: WindowHandle<Editor>) -> anyhow::Result<()> {
    use gpui::{AppContext, Keystroke};
    // A draw of the active document can refresh the menu between key presses.
    // Change the document's language along with the application menu.
    let locale = |app: &mut AsyncApp, language: &str| -> anyhow::Result<Prefs> {
        doc.update(app, |ed, w, cx| {
            ed.command(&format!("set:locale:{language}"), w, cx);
            ed.prefs.clone()
        })
    };
    let prefs = locale(app, "English")?;
    app.update(|cx| menus::install(cx, &prefs, &[], &[]));
    let main = NSApplication::sharedApplication(MainThreadMarker::new().unwrap())
        .mainMenu()
        .context("no app menu")?;
    for (group, command, key) in [
        ("Paragraph", "Heading 2", "j"),
        ("Format", "Superscript", "y"),
    ] {
        let sub = item(&main, group)
            .and_then(|e| e.submenu())
            .context("missing override group")?;
        let actual = item(&sub, command).context("missing overridden item")?;
        ensure!(
            actual.keyEquivalent().to_string() == key
                && actual.keyEquivalentModifierMask().bits() & (15 << 17) == 0x180000,
            "AppKit did not set {command}"
        );
    }
    let help = milktown::help::article("shortcuts", &prefs);
    ensure!(
        help.contains("Heading 2　`` ⌥⌘J ``")
            && help.contains("Superscript　`` ⌥⌘Y ``")
            && !help.contains("Heading 2　`` ⌘2 ``"),
        "custom shortcuts missing from help"
    );
    let before = doc.update(app, |ed, _, _| {
        ed.doc.to(2, false);
        ed.doc.source()
    })?;
    let press = |app: &mut AsyncApp, key: &'static str| -> anyhow::Result<String> {
        let key = Keystroke::parse(key)?;
        app.update_window(doc.into(), |_, w, cx| w.dispatch_keystroke(key, cx))?;
        doc.update(app, |ed, _, _| ed.doc.source())
    };
    ensure!(
        press(app, "cmd-2")? == before,
        "default key still active after AppKit override"
    );
    ensure!(
        press(app, "cmd-alt-j")? == format!("#{before}"),
        "override did not route to editor"
    );
    doc.update(app, |ed, w, cx| {
        ed.command("undo", w, cx);
        ed.doc.select(2..8);
    })?;
    let sup = press(app, "cmd-alt-y")?;
    ensure!(sup.starts_with("# ^纸鸢^"), "unbound menu override {sup:?}");
    doc.update(app, |ed, w, cx| ed.command("undo", w, cx))?;
    ensure!(
        doc.update(app, |ed, _, _| ed.doc.source() == before)?,
        "shortcut changes not undoable"
    );
    for (stroke, command, prefix) in [
        ("cmd-alt-up", "Heading 3　`` ⌥⌘↑ ``", "##"),
        ("cmd-alt-down", "Heading 4　`` ⌥⌘↓ ``", "###"),
        ("cmd-alt-left", "Heading 5　`` ⌥⌘← ``", "####"),
        ("cmd-alt-right", "Heading 6　`` ⌥⌘→ ``", "#####"),
    ] {
        ensure!(help.contains(command), "help lacks {command}");
        ensure!(
            press(app, stroke)? == format!("{prefix}{before}"),
            "wrong heading for {stroke}"
        );
        doc.update(app, |ed, w, cx| ed.command("undo", w, cx))?;
    }
    ensure!(
        help.contains("Subscript　`` ⌥⌘F10 ``"),
        "function key missing"
    );
    ensure!(
        press(app, "cmd-alt-f10")?.starts_with("# ~纸鸢~"),
        "function key did not format the selected text"
    );
    doc.update(app, |ed, w, cx| ed.command("undo", w, cx))?;
    ensure!(
        doc.update(app, |ed, _, _| ed.doc.source())? == before,
        "failed to restore original text after function-key formatting"
    );
    let prefs = locale(app, "简体中文")?;
    app.update(|cx| menus::install(cx, &prefs, &[], &[]));
    let zh = milktown::help::article("shortcuts", &prefs);
    ensure!(
        zh.contains("二级标题　`` ⌘2 ``") && !zh.contains("⌥⌘J"),
        "customizations for English leaked into Chinese"
    );
    doc.update(app, |ed, _, _| ed.doc.to(2, false))?;
    let restored = press(app, "cmd-2")?;
    ensure!(
        restored == format!("#{before}"),
        "default was not restored after switching language: {restored:?}"
    );
    doc.update(app, |ed, w, cx| ed.command("undo", w, cx))?;
    let prefs = locale(app, "English")?;
    app.update(|cx| menus::install(cx, &prefs, &[], &[]));
    Ok(())
}
