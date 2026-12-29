//! AppKit text shaping and gpui's key dispatcher both need the main thread.
use gpui::{
    AppContext, Bounds, Context, EntityInputHandler, HeadlessAppContext, Keystroke, MouseButton,
    MouseDownEvent, MouseUpEvent, PlatformInput, Window, WindowHandle, point, px, size,
};
use milktown::{
    editor::{Editor, Runtime, Start},
    mac, menus,
    settings::Prefs,
    table::Table,
};
use serde_json::json;
use std::{
    fs,
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

#[path = "fixtures/inline.rs"]
mod inline;
mod plain_compare;

#[path = "parity/mod.rs"]
mod parity;

struct Harness {
    cx: HeadlessAppContext,
    win: WindowHandle<Editor>,
    checks: Vec<String>,
}
impl Harness {
    fn new() -> Self {
        mac::call("initialize", json!({}));
        let mut cx = HeadlessAppContext::with_platform(
            gpui_platform::current_text_system(),
            Arc::new(()),
            gpui_platform::current_headless_renderer,
        );
        cx.update(|app| {
            let mut prefs = Prefs::default();
            prefs.set("follow", false);
            prefs.set("online", false);
            app.set_global(Runtime::new(prefs, true));
            menus::keys(app);
        });
        let win = cx
            .open_window(size(px(960.), px(700.)), |w, app| {
                app.new(|c| Editor::new(Start::Blank, w, c))
            })
            .unwrap();
        let mut test = Self {
            cx,
            win,
            checks: vec![],
        };
        test.draw();
        test
    }
    fn draw(&mut self) {
        self.cx.run_until_parked();
        self.cx
            .update_window(self.win.into(), |_, w, cx| w.draw(cx).clear(cx))
            .unwrap();
    }
    fn apply<R>(
        &mut self,
        body: impl FnOnce(&mut Editor, &mut Window, &mut Context<Editor>) -> R,
    ) -> R {
        self.win.update(&mut self.cx, body).unwrap()
    }
    fn key(&mut self, key: &'static str) {
        let handled = self
            .cx
            .update_window(self.win.into(), |_, w, cx| {
                w.dispatch_keystroke(Keystroke::parse(key).unwrap(), cx)
            })
            .unwrap();
        assert!(handled, "No handler for {key}");
        self.draw()
    }
    fn act(&mut self, id: &str) {
        self.apply(|ed, w, cx| ed.command(id, w, cx));
        self.draw()
    }
    fn text(&mut self, s: &str) {
        self.apply(|ed, w, cx| ed.replace_text_in_range(None, s, w, cx));
        self.draw()
    }
    fn source(&mut self) -> String {
        self.apply(|ed, _, _| ed.doc.source())
    }
    fn selected(&mut self) -> String {
        self.apply(|ed, _, _| ed.doc.selected())
    }
    fn scroll_settings(&mut self, pixels: f32) {
        self.cx
            .update_window(self.win.into(), |_, w, cx| {
                w.dispatch_event(
                    PlatformInput::Scroll(gpui::ScrollEvent {
                        position: point(px(550.), px(250.)),
                        delta: gpui::ScrollDelta::Pixels(point(px(0.), px(-pixels))),
                        ..Default::default()
                    }),
                    cx,
                );
            })
            .unwrap();
        self.draw();
    }
    fn click(&mut self, x: f32, y: f32, shift: bool) {
        self.click_button(x, y, shift, MouseButton::Left)
    }
    fn click_button(&mut self, x: f32, y: f32, shift: bool, button: MouseButton) {
        self.cx
            .update_window(self.win.into(), |_, w, cx| {
                let p = point(px(x), px(y));
                w.simulate_mouse_move(p, cx);
                let modifiers = gpui::Modifiers {
                    shift,
                    ..Default::default()
                };
                w.dispatch_event(
                    PlatformInput::MouseDown(MouseDownEvent {
                        button,
                        position: p,
                        modifiers,
                        click_count: 1,
                        first_mouse: false,
                    }),
                    cx,
                );
                w.dispatch_event(
                    PlatformInput::MouseUp(MouseUpEvent {
                        button,
                        position: p,
                        modifiers,
                        click_count: 1,
                    }),
                    cx,
                )
            })
            .unwrap();
        self.draw()
    }
    fn drag_text(&mut self, from: usize, to: usize, count: usize, copy: bool) {
        let (a, b) = self.apply(|ed, _, _| (ed.page.caret(from), ed.page.caret(to)));
        self.cx
            .update_window(self.win.into(), |_, w, cx| {
                let point_at = |r: milktown::paint::Rect| point(px(r.x + 0.5), px(r.y + 40.));
                let modifiers = gpui::Modifiers {
                    alt: copy,
                    ..Default::default()
                };
                w.dispatch_event(
                    PlatformInput::MouseDown(MouseDownEvent {
                        button: MouseButton::Left,
                        position: point_at(a),
                        modifiers,
                        click_count: count,
                        first_mouse: false,
                    }),
                    cx,
                );
                w.dispatch_event(
                    PlatformInput::MouseMove(gpui::MouseMoveEvent {
                        position: point_at(b),
                        pressed_button: Some(MouseButton::Left),
                        modifiers,
                    }),
                    cx,
                );
                w.dispatch_event(
                    PlatformInput::MouseUp(MouseUpEvent {
                        button: MouseButton::Left,
                        position: point_at(b),
                        modifiers,
                        click_count: count,
                    }),
                    cx,
                )
            })
            .unwrap();
        self.draw()
    }
    fn pass(&mut self, name: &str) {
        self.checks.push(name.to_owned());
        println!("test interaction::{name} ... ok")
    }
}
fn main() -> anyhow::Result<()> {
    let home = std::env::temp_dir().join(format!(
        "milktown-tests-{}-{}",
        std::process::id(),
        milktown::storage::now()
    ));
    fs::create_dir_all(&home)?;
    // The harness is single-threaded until the app starts.
    unsafe {
        std::env::set_var("MILKTOWN_HOME", &home);
        std::env::set_var("MILKTOWN_TEST_CLIPBOARD", "isolated")
    }
    if std::env::args_os()
        .nth(1)
        .is_some_and(|arg| arg == "--update-fixtures")
    {
        parity::updates::child(&home)?;
        return Ok(fs::remove_dir_all(home)?);
    }
    if std::env::args_os()
        .nth(1)
        .is_some_and(|arg| arg == "--layout-fonts")
    {
        parity::layout::fallback_font_input();
        return Ok(fs::remove_dir_all(home)?);
    }
    let mut h = Harness::new();
    plain_compare::run(&mut h, &home)?;
    escape_completion(&mut h)?;
    parity::run(&mut h, &home)?;
    assert_eq!(mac::call("services-install", json!({})), true);
    mac::call("copy", json!({"text":"# 来自服务 🍃"}));
    assert_eq!(
        mac::call("services-test", json!({})),
        json!({"text":"# 来自服务 🍃","generation":12})
    );
    assert_eq!(
        mac::call("services-take", json!({})),
        json!(["# 来自服务 🍃"])
    );
    assert!(mac::call("services-take", json!({})).is_null());
    h.pass("services_provider_and_selection_roundtrip");
    h.click_button(101., 83., false, MouseButton::Right);
    h.click(156., 205., false);
    h.click(326., 207., false);
    assert_eq!(h.source(), "# ");
    h.act("undo");
    assert_eq!(h.source(), "");
    h.click_button(101., 83., false, MouseButton::Right);
    h.click(156., 205., false);
    // The checkmark starts on Paragraph and Down wraps to the first heading.
    h.key("down");
    h.key("down");
    h.key("enter");
    assert_eq!(h.source(), "## ");
    h.act("undo");
    assert_eq!(h.source(), "");
    h.pass("gpui_context_paragraph_heading_mouse_keyboard_and_undo");
    for head in ["10. North", "- [x] done", "> 7. quoted", "> - [ ] nested"] {
        h.text(head);
        h.key("shift-enter");
        let first = h.source().len();
        h.text("海");
        let content = h.source();
        h.key("left");
        assert_eq!(h.apply(|ed, _, _| ed.doc.cursor()), first);
        h.apply(|ed, _, _| {
            let r = &ed.page.rows;
            assert_eq!(r[0].rect.x, r[1].rect.x, "{content:?}");
            assert_eq!(r[1].projection.text, "海");
        });
        h.key("left");
        assert_eq!(h.apply(|ed, _, _| ed.doc.cursor()), head.len());
        h.key("right");
        assert_eq!(h.apply(|ed, _, _| ed.doc.cursor()), first);
        h.key("backspace");
        assert_eq!(h.source(), format!("{head}海"));
        h.key("cmd-z");
        assert_eq!(h.source(), content);
        h.act(&format!("goto:{}", head.len()));
        h.key("delete");
        assert_eq!(h.source(), format!("{head}海"));
        h.key("cmd-a");
        h.key("backspace");
    }
    h.pass("list_continuation_caret_x_arrow_delete_backspace_undo");
    h.key("h");
    h.key("i");
    h.key("enter");
    h.key("shift-a");
    assert_eq!(h.source(), "hi\n\nA");
    h.key("shift-enter");
    h.key("b");
    assert_eq!(h.source(), "hi\n\nA\nb");
    h.pass("keyboard_and_return");
    h.key("cmd-a");
    h.act("statistics");
    h.click(906., 94., false);
    assert_eq!(
        h.apply(|ed, _, _| ed.prefs.get("unit").to_owned()),
        "Characters"
    );
    assert_eq!(h.selected(), h.source());
    h.act("statusbar");
    h.click(914., 684., false);
    h.click(904., 641., false);
    assert_eq!(h.apply(|ed, _, _| ed.prefs.get("unit").to_owned()), "Words");
    h.act("statusbar");
    h.pass("title_and_status_count_switch_while_selected");
    h.key("cmd-a");
    h.text("🌊 seaside tide [notes](https://example.org)");
    let tide = h.source().find("tide").unwrap();
    h.act(&format!("goto:{}", tide + 1));
    h.key("cmd-ctrl-d");
    assert_eq!(h.selected(), "tide");
    let point_at = h.apply(|ed, _, _| ed.page.caret(7));
    h.cx.update_window(h.win.into(), |_, w, cx| {
        w.simulate_mouse_move(point(px(point_at.x + 0.5), px(point_at.y + 40.)), cx);
        for stage in [
            gpui::PressureStage::Normal,
            gpui::PressureStage::Force,
            gpui::PressureStage::Zero,
        ] {
            w.dispatch_event(
                PlatformInput::MousePressure(gpui::MousePressureEvent {
                    position: point(px(point_at.x + 0.5), px(point_at.y + 40.)),
                    stage,
                    pressure: 0.96,
                    ..Default::default()
                }),
                cx,
            );
        }
    })
    .unwrap();
    h.draw();
    assert_eq!(h.selected(), "seaside");
    let before_context = h.source();
    h.click_button(
        point_at.x + 0.5,
        point_at.y + 40.,
        false,
        MouseButton::Right,
    );
    assert_eq!(h.selected(), "seaside");
    h.key("escape");
    for id in ["paragraph-menu", "format-menu"] {
        let label = menus::lookup(id).unwrap();
        assert_ne!(label.en, id);
        assert_ne!(label.zh, id);
        h.act(id);
        h.key("escape");
    }
    h.act("context-services");
    h.key("enter");
    h.key("escape");
    assert_eq!(h.source(), before_context);
    h.pass("right_click_bilingual_format_menus_and_empty_services_do_not_edit");
    let link = h.source().find("notes").unwrap();
    h.act(&format!("goto:{}", link + 1));
    h.key("cmd-ctrl-d");
    h.key("down");
    h.key("enter");
    assert_eq!(mac::call("paste", json!({}))["text"], "https://example.org");
    assert_eq!(h.source(), "🌊 seaside tide [notes](https://example.org)");
    h.pass("mac_lookup_pressure_hit_utf16_and_link_preview");
    h.key("cmd-a");
    h.text("🍃");
    for (s, sel) in [("n", 1), ("ni", 2), ("nihao", 5)] {
        h.apply(|ed, w, cx| {
            ed.replace_and_mark_text_in_range(None, s, Some(sel..sel), w, cx);
            assert_eq!(ed.marked_text_range(w, cx), Some(2..2 + sel));
        });
        h.draw()
    }
    h.apply(|ed, w, cx| {
        let bounds = ed.bounds_for_range(2..7, Bounds::default(), w, cx).unwrap();
        assert!(bounds.size.width > px(10.));
        assert_eq!(ed.selected_text_range(false, w, cx).unwrap().range, 7..7)
    });
    h.text("你好");
    assert_eq!(h.source(), "🍃你好");
    h.key("cmd-z");
    assert_eq!(h.source(), "🍃");
    h.key("cmd-shift-z");
    assert_eq!(h.source(), "🍃你好");
    h.pass("ime_utf16_composition_undo_redo");
    h.key("cmd-a");
    h.key("cmd-b");
    assert_eq!(h.source(), "**🍃你好**");
    h.key("cmd-b");
    assert_eq!(h.source(), "🍃你好");
    h.key("right");
    h.text("👨‍👩‍👧‍👦");
    h.key("backspace");
    assert_eq!(h.source(), "🍃你好");
    h.pass("bold_and_family_emoji_delete");
    h.key("cmd-a");
    h.text("Alpha\n\n中文输入\n\nOmega");
    let (first, last) = h.apply(|ed, _, _| {
        let a = ed.page.caret(0);
        let b = ed.page.caret(ed.doc.len());
        (a, b)
    });
    h.click(first.x + 1., first.y + 40., false);
    h.click(last.x + 8., last.y + 40., true);
    assert_eq!(h.selected(), "Alpha\n\n中文输入\n\nOmega");
    h.text("replaced");
    h.key("cmd-z");
    assert_eq!(h.source(), "Alpha\n\n中文输入\n\nOmega");
    h.pass("mouse_cross_block_selection");
    h.key("cmd-a");
    h.text("one two three");
    h.drag_text(1, 5, 2, false);
    assert_eq!(h.selected(), "one two");
    h.drag_text(1, 13, 1, false);
    assert_eq!(h.source(), " threeone two");
    assert_eq!(h.selected(), "one two");
    h.drag_text(8, 0, 1, true);
    assert_eq!(h.source(), "one two threeone two");
    h.key("cmd-z");
    h.key("cmd-z");
    assert_eq!(h.source(), "one two three");
    h.pass("double_click_word_drag_move_and_option_copy");
    h.key("cmd-a");
    let wrapped = "在海边读一本很长的书。".repeat(20);
    h.text(&wrapped);
    h.key("cmd-up");
    let (edge, x, y, next_y) = h.apply(|ed, _, _| {
        let first = &ed.page.rows[0];
        let second = &ed.page.rows[1];
        assert_eq!(first.logical, second.logical);
        assert_eq!(first.range().end, second.range().start);
        (
            first.range().end,
            first.x_at(first.range().end),
            first.rect.y,
            second.rect.y,
        )
    });
    h.key("cmd-right");
    let cursor =
        |h: &mut Harness| h.apply(|ed, _, _| (ed.doc.cursor(), ed.page.caret(ed.doc.cursor()).y));
    assert_eq!(cursor(&mut h), (edge, y));
    h.key("cmd-left");
    assert_eq!(cursor(&mut h), (0, y));
    h.key("cmd-shift-right");
    assert_eq!(h.selected(), &wrapped[..edge]);
    assert_eq!(cursor(&mut h), (edge, y));
    h.click(x + 2., y + 40., false);
    assert_eq!(cursor(&mut h), (edge, y));
    h.key("down");
    assert_eq!(cursor(&mut h).1, next_y);
    h.key("up");
    assert_eq!(cursor(&mut h), (edge, y));
    h.key("right");
    assert_eq!(cursor(&mut h).1, next_y);
    h.key("cmd-left");
    assert_eq!(cursor(&mut h), (edge, next_y));
    h.text("🐳");
    assert_eq!(
        h.source(),
        format!("{}🐳{}", &wrapped[..edge], &wrapped[edge..])
    );
    h.pass("soft_wrap_line_end_click_arrows_and_selection");
    h.key("cmd-/");
    assert!(h.apply(|ed, _, _| ed.modes.source));
    h.key("cmd-/");
    assert!(!h.apply(|ed, _, _| ed.modes.source));
    h.key("cmd-a");
    h.text("Hello 世界\n\n世界 hello");
    h.key("cmd-h");
    h.text("世界");
    h.key("tab");
    h.text("Moon");
    h.act("replace-all");
    assert_eq!(h.source(), "Hello Moon\n\nMoon hello");
    h.key("escape");
    h.key("cmd-z");
    assert_eq!(h.source(), "Hello 世界\n\n世界 hello");
    h.pass("source_mode_and_find_replace");
    h.key("cmd-a");
    let original = "🫧 Team 17\r\n\r\nteam 20 和 Team 93";
    h.text(original);
    h.key("cmd-h");
    h.key("cmd-a");
    h.text(r"Team (\d+)");
    h.act("regex");
    h.act("case");
    h.key("tab");
    h.key("cmd-a");
    h.text("$1号");
    h.act("replace-all");
    assert_eq!(h.source(), "🫧 17号\r\n\r\nteam 20 和 93号");
    h.act("case");
    h.act("regex");
    h.key("escape");
    h.key("cmd-z");
    assert_eq!(h.source(), original);
    h.key("cmd-h");
    h.key("cmd-a");
    h.text("Tea");
    h.act("words");
    h.key("tab");
    h.key("cmd-a");
    h.text("X");
    h.act("replace-all");
    assert_eq!(h.source(), original);
    h.act("words");
    h.key("escape");
    h.pass("unicode_regex_groups_word_boundary_crlf_and_undo");
    h.key("cmd-a");
    let slow = format!("prefix {}!", "a".repeat(98));
    h.text(&slow);
    h.key("cmd-h");
    h.key("cmd-a");
    h.text("prefix|(a+)+$");
    h.act("regex");
    h.act("replace-all");
    assert_eq!(h.source(), slow);
    h.act("regex");
    h.key("escape");
    h.pass("interrupted_regex_never_applies_partial_replace_all");
    for locale in ["English", "简体中文"] {
        h.act(&format!("set:locale:{locale}"));
        h.key("cmd-a");
        h.text("Reed reed reeds REED");
        h.act("top-doc");
        h.key("cmd-f");
        h.key("cmd-a");
        h.text("reed");
        assert_eq!(h.selected(), "Reed");
        h.click(719., 43., false); // case
        assert_eq!(h.selected(), "reed");
        h.click(746., 43., false); // whole words
        h.click(719., 43., false);
        h.click(834., 43., false);
        assert_eq!(h.selected(), "REED");
        h.click(807., 43., false);
        assert_eq!(h.selected(), "reed");
        h.click(48., 43., false);
        h.key("down");
        h.key("enter");
        h.key("tab");
        h.key("cmd-a");
        h.text("风");
        h.click(912., 74., false);
        assert_eq!(h.source(), "风 风 reeds 风");
        h.act("mode-find");
        h.key("cmd-a");
        h.text("水".repeat(240).as_str());
        h.key("cmd-a");
        h.text("风");
        h.key("cmd-f");
        h.act("top-doc");
        h.text("草 ");
        h.key("cmd-g");
        assert_eq!(h.selected(), "风");
        h.key("cmd-shift-g");
        assert_eq!(h.selected(), "风");
        h.key("cmd-f");
        h.click(746., 43., false);
        h.key("escape");
    }
    h.pass("bilingual_find_switches_replace_mode_long_input_toggle_and_repeat_after_edit");
    h.key("cmd-a");
    h.text("- [ ] Task\n\nDone");
    let r = h.apply(|ed, _, _| {
        ed.page
            .art
            .iter()
            .find(|a| a.action.as_ref().is_some_and(|s| s.starts_with("check:")))
            .unwrap()
            .rect
    });
    h.click(r.x + r.w * 0.5, r.y + 30. + r.h * 0.5, false);
    assert_eq!(h.source(), "- [x] Task\n\nDone");
    h.key("cmd-up");
    h.key("cmd-right");
    h.key("enter");
    assert_eq!(h.source(), "- [x] Task\n- [ ] \n\nDone");
    h.key("enter");
    assert!(!h.source().contains("\n- [ ]"));
    h.pass("task_hit_testing_and_continuation");
    h.key("cmd-a");
    let ragged =
        "| ID | City | Tag |\r\n| -- | --- | --- |\r\n| 1 |\r\n| 2 | 中文测试 | ... |\r\n\r\nend";
    h.text(ragged);
    let first = ragged.find(" 1 |").unwrap() + 2;
    h.act(&format!("goto:{first}"));
    h.key("tab");
    h.key("right");
    let (x, y) = h.apply(|ed, _, _| {
        assert_eq!(Table::current(&ed.doc).unwrap().at, (1, 2));
        let caret = ed.page.caret(ed.doc.cursor());
        let (rect, w) = ed.page.active_table.as_ref().unwrap();
        assert!(caret.x > rect.x + w[0] + w[1]);
        (rect.x + w[0] + 15., caret.y + 30. + 4.)
    });
    assert_eq!(h.source(), ragged);
    h.click(x, y, false);
    assert_eq!(
        h.apply(|ed, _, _| Table::current(&ed.doc).unwrap().at),
        (1, 1)
    );
    h.text("上海");
    assert!(h.source().contains("| 1 | 上海 |"));
    h.key("cmd-z");
    assert_eq!(h.source(), ragged);
    h.pass("sparse_table_mouse_tab_cursor_and_undo");
    let p = ragged.find("测试").unwrap();
    h.act(&format!("goto:{p}"));
    h.key("cmd-backspace");
    assert_eq!(h.source(), ragged.replace("中文测试", "测试"));
    h.key("cmd-z");
    h.key("cmd-delete");
    assert_eq!(h.source(), ragged.replace("中文测试", "中文"));
    h.key("cmd-z");
    h.act(&format!("goto:{}", ragged.find(" ...").unwrap() + 3));
    h.key("alt-backspace");
    assert_eq!(h.source(), ragged.replace("...", "."));
    h.key("cmd-z");
    h.apply(|ed, _, _| ed.doc.select(p..ragged.find(" ...").unwrap() + 4));
    h.text("🌱");
    assert_eq!(h.source(), ragged.replace("中文测试 | ...", "中文🌱 | "));
    h.key("cmd-z");
    assert_eq!(h.source(), ragged);
    h.pass("deletions_and_cross_cell_replacement_keep_structure");
    let end = ragged.find(" ...").unwrap() + 4;
    let r = h.apply(|ed, _, _| {
        ed.doc.select(milktown::document::Selection {
            anchor: end,
            head: p,
        });
        ed.doc.utf16_range(p..end)
    });
    h.apply(|ed, w, cx| {
        ed.replace_and_mark_text_in_range(Some(r.clone()), "zh", Some(2..2), w, cx);
        assert_eq!(ed.marked_text_range(w, cx), Some(r.start..r.start + 2));
        assert_eq!(ed.doc.source(), ragged.replace("测试 | ...", "zh | "));
    });
    h.draw();
    h.apply(|ed, w, cx| {
        ed.replace_and_mark_text_in_range(None, "zhong", Some(0..5), w, cx);
        assert_eq!(ed.doc.selected(), "zhong");
        assert_eq!(ed.marked_text_range(w, cx), Some(r.start..r.start + 5));
        ed.replace_text_in_range(None, "中🙂", w, cx);
        assert!(ed.doc.marked.is_none());
        assert_eq!(Table::current(&ed.doc).unwrap().at, (2, 1));
    });
    h.draw();
    assert_eq!(h.source(), ragged.replace("测试 | ...", "中🙂 | "));
    h.key("cmd-z");
    assert_eq!(h.source(), ragged);
    h.apply(|ed, w, cx| {
        assert_eq!(ed.doc.sel.anchor, end);
        assert_eq!(ed.doc.sel.head, p);
        ed.replace_text_in_range(Some(r), "直接提交", w, cx);
    });
    assert_eq!(h.source(), ragged.replace("测试 | ...", "直接提交 | "));
    h.key("cmd-z");
    assert_eq!(h.source(), ragged);
    h.pass("cross_cell_ime_composition_explicit_range_and_single_undo");
    h.key("cmd-a");
    h.key("cmd-alt-t");
    h.key("enter");
    assert_eq!(
        h.apply(|ed, _, _| Table::current(&ed.doc).unwrap().rows.len()),
        3
    );
    h.text("Name");
    h.key("tab");
    h.text("Note");
    h.act("row-after");
    h.act("col-after");
    h.act("align-center");
    h.apply(|ed, _, _| {
        let t = Table::current(&ed.doc).unwrap();
        assert_eq!((t.rows.len(), t.delim.len()), (4, 4));
        assert_eq!(t.rows[0][0], "Name");
        assert_eq!(t.rows[0][1], "Note");
    });
    h.pass("table_dialog_and_edits");
    h.key("cmd-a");
    h.text("| Name | 城市 |");
    h.key("enter");
    h.text("林");
    h.key("tab");
    h.text("苏州");
    h.key("cmd-e");
    assert_eq!(h.selected(), "苏州");
    h.key("cmd-enter");
    h.text("北京");
    h.key("cmd-l");
    assert!(h.selected().starts_with('|') && h.selected().contains("北京"));
    h.key("cmd-shift-backspace");
    assert!(!h.source().contains("北京") && h.source().contains("苏州"));
    h.act("resize-table");
    h.act("cell-grid:5,7");
    h.apply(|ed, _, _| {
        let t = Table::current(&ed.doc).unwrap();
        assert_eq!((t.rows.len(), t.delim.len()), (7, 5))
    });
    h.pass("table_completion_shortcuts_and_picker");
    h.key("cmd-a");
    h.text("| ID | Description | Qty |\r\n| -- | ----- | --- |\r\n| 1 | Very long description, with some details | 5 |");
    let original = h.source();
    let pos = original.find("5 |").unwrap();
    h.act(&format!("goto:{pos}"));
    let (x, y) = h.apply(|ed, _, _| {
        let (r, widths) = ed.page.active_table.as_ref().unwrap();
        assert_eq!(widths.len(), 3);
        assert!(widths[1] > widths[0] * 2.);
        assert!((widths.iter().sum::<f32>() - r.w).abs() < 0.01);
        (r.x + widths[0] + 35., r.y + 30. - 16.)
    });
    h.click(x, y, false);
    assert_eq!(h.source(), original.replace("-----", ":---:"));
    assert_eq!(h.apply(|ed, _, _| ed.doc.cursor()), pos);
    h.act("column-right:0");
    assert_eq!(h.apply(|ed, _, _| ed.doc.cursor()), pos + 2);
    h.key("cmd-z");
    h.key("cmd-z");
    assert_eq!(h.source(), original);
    h.pass("column_toolbar_uses_measured_widths_and_preserves_caret");
    h.act("resize-table");
    h.text("0");
    h.key("enter");
    assert_eq!(h.source(), original);
    h.text("4");
    h.key("tab");
    h.text("1200");
    h.key("enter");
    assert_eq!(h.source(), original);
    h.text("7");
    h.key("enter");
    let table = h.apply(|ed, _, _| Table::current(&ed.doc).unwrap());
    assert_eq!((table.rows.len(), table.delim.len()), (7, 4));
    h.pass("table_size_validation_retains_dialog_and_source");
    h.key("cmd-a");
    h.text("| Note | B |\n| --- | --- |\n| A<br/>second | z |\n\nend");
    h.apply(|ed, _, _| {
        let rows = ed
            .page
            .rows
            .iter()
            .filter(|r| r.logical == 2)
            .collect::<Vec<_>>();
        assert_eq!(rows.len(), 3);
        assert!(rows[1].rect.y >= rows[0].rect.bottom());
        assert_eq!(
            ed.page.hit(rows[2].rect.x - 40., rows[0].rect.y + 4.),
            ed.doc.index.lines[2].start + 3
        );
    });
    let original = h.source();
    let pos = original.find(" z |").unwrap() + 1;
    h.act(&format!("goto:{pos}"));
    h.key("backspace");
    assert_eq!(h.source(), original);
    h.key("left");
    assert_eq!(
        h.apply(|ed, _, _| ed.doc.cursor()),
        original.find("second").unwrap() + 6
    );
    h.key("right");
    h.key("shift-enter");
    assert!(h.source().contains("<br>z |"));
    h.key("cmd-z");
    assert_eq!(h.source(), original);
    h.pass("table_breaks_click_area_and_cell_edges");
    mac::clipboard("北\t风\n南\t雨", None);
    h.key("cmd-v");
    assert!(h.source().contains("北") && h.source().contains("雨"));
    assert_eq!(
        h.apply(|ed, _, _| Table::current(&ed.doc).unwrap().rows.len()),
        3
    );
    h.key("cmd-z");
    assert_eq!(h.source(), original);
    h.pass("spreadsheet_clipboard_rows_columns_and_undo");
    h.key("cmd-a");
    h.text("first\nsecond\n\nlast");
    h.act("goto:2");
    h.key("cmd-e");
    assert_eq!(h.selected(), "first\nsecond");
    h.act("footnote");
    assert_eq!(h.source(), "first\nsecond[^1]\n\nlast\n\n[^1]: ");
    h.text("说明");
    h.act("goto:14");
    h.act("open-link");
    assert_eq!(
        h.apply(|ed, _, _| ed.doc.cursor()),
        h.source().find("[^1]:").unwrap()
    );
    h.pass("paragraph_selection_and_footnote_navigation");
    h.key("cmd-a");
    h.text("```rust\nfn main() {}\n```\n\nend");
    h.act("goto:12");
    h.act("language");
    h.text("pyth");
    h.key("tab");
    assert_eq!(h.source(), "```python\nfn main() {}\n```\n\nend");
    h.apply(|ed, _, _| assert_eq!(ed.doc.cursor(), 14));
    h.key("cmd-z");
    assert_eq!(h.source(), "```rust\nfn main() {}\n```\n\nend");
    h.act("language");
    h.text("java");
    h.key("escape");
    h.key("cmd-a");
    assert_eq!(h.selected(), "fn main() {}");
    h.key("cmd-a");
    assert_eq!(h.source(), h.selected());
    h.pass("code_language_completion_and_selection");
    h.text("```javascript\nfunction greet(name) {\n  return name;\n}\n```\n");
    h.act("goto:18");
    let gutter = |h: &mut Harness, n: usize| {
        let (x, y) = h.apply(|ed, _, _| {
            let r = ed
                .page
                .art
                .iter()
                .filter(|a| a.action.as_deref() == Some("code-gutter"))
                .nth(n)
                .unwrap()
                .rect;
            (r.x + r.w - 2., r.y + 40.)
        });
        h.click(x, y, n != 0);
    };
    gutter(&mut h, 0);
    assert_eq!(h.selected(), "function greet(name) {");
    gutter(&mut h, 1);
    assert_eq!(h.selected(), "function greet(name) {\n  return name;");
    h.key("cmd-a");
    h.key("cmd-a");
    h.pass("code_gutter_click_and_extend");
    h.act("source");
    h.key("cmd-a");
    let snippet = "```rust\r\n/*\r\nfirst\r\nsecond\r\nthird\r\nlet 笔记 = 23;\r\n*/\r\n```\r\n\r\n**原文** :smile:";
    h.text(snippet);
    let tokens = |h: &mut Harness| {
        h.apply(|ed, _, _| {
            let p = &ed
                .page
                .rows
                .iter()
                .find(|row| row.logical == 5)
                .unwrap()
                .projection;
            assert_eq!(p.text, "let 笔记 = 23;");
            p.spans
                .iter()
                .map(|s| s.flags / milktown::markdown::TOKEN)
                .collect::<Vec<_>>()
        })
    };
    assert_eq!(tokens(&mut h), [4]);
    let a = snippet.find("/*").unwrap();
    h.apply(|ed, _, _| ed.doc.select(a..a + 2));
    h.text("//");
    assert!(tokens(&mut h).contains(&1));
    h.key("cmd-z");
    assert_eq!(tokens(&mut h), [4]);
    h.apply(|ed, _, _| {
        for row in &ed.page.rows {
            assert_eq!(ed.doc.slice(row.range()), row.projection.text);
        }
    });
    assert_eq!(h.source(), snippet);
    h.act("source");
    h.act("bottom-doc");
    h.pass("source_fence_highlighting_multiline_invalidation_and_undo");
    h.key("cmd-a");
    let long = format!(
        "```rust\n\n{}*/\n```\n\nend",
        "let 名称 = \"汉字🌕\"; let x = 42;\n".repeat(310)
    );
    h.text(&long);
    h.act("goto:8");
    h.text("/*");
    h.act("source");
    let colored = |h: &mut Harness, expected: u32| {
        let deadline = Instant::now() + Duration::from_secs(6);
        loop {
            mac::call("pump", json!({"seconds":0.018}));
            h.apply(|ed, w, cx| ed.tick(w, cx));
            h.draw();
            let ready = h.apply(|ed, _, _| {
                let row = ed.page.rows.iter().find(|r| r.logical == 128).unwrap();
                assert_eq!(row.projection.text, "let 名称 = \"汉字🌕\"; let x = 42;");
                assert_eq!(row.projection.text, ed.doc.slice(row.range()));
                let pos = row.projection.text.find("42").unwrap();
                row.projection.spans.iter().any(|sp| {
                    sp.src.contains(&pos) && sp.flags / milktown::markdown::TOKEN == expected
                })
            });
            if ready {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "timed out waiting for syntax category {expected}"
            );
        }
    };
    colored(&mut h, 4);
    h.key("cmd-z");
    assert_eq!(h.source(), long);
    h.act("source");
    colored(&mut h, 3);
    h.act("bottom-doc");
    h.pass("async_syntax_ignores_stale_results_and_maps_surrogate_pairs");
    h.key("cmd-a");
    h.text("before");
    h.act("readonly");
    h.text("after");
    h.key("backspace");
    assert_eq!(h.source(), "before");
    h.act("readonly");
    h.pass("read_only_input_guard");
    h.key("cmd-a");
    h.text("列表");
    h.key("cmd-alt-x");
    assert_eq!(h.source(), "- [ ] 列表");
    h.key("cmd-[");
    assert_eq!(h.source(), "    - [ ] 列表");
    h.key("cmd-]");
    assert_eq!(h.source(), "- [ ] 列表");
    h.key("ctrl-x");
    assert_eq!(h.source(), "- [x] 列表");
    h.key("enter");
    h.text("检查");
    h.key("cmd-a");
    h.act("mark-done");
    assert_eq!(h.source(), "- [x] 列表\n- [x] 检查");
    h.act("mark-todo");
    assert_eq!(h.source(), "- [ ] 列表\n- [ ] 检查");
    h.pass("indent_shortcuts_and_bulk_tasks");
    h.key("cmd-a");
    h.text("## Title\n\nnext");
    h.key("cmd-up");
    h.text("A ");
    assert_eq!(h.source(), "## A Title\n\nnext");
    h.key("cmd-left");
    h.key("backspace");
    assert_eq!(h.source(), "A Title\n\nnext");
    h.key("cmd-z");
    h.key("cmd-up");
    h.key("enter");
    assert_eq!(h.source(), "\n## A Title\n\nnext");
    h.pass("hidden_heading_prefix_and_enter");
    h.key("cmd-a");
    h.text("Heading\r\n======\r\n\r\nbody");
    h.key("cmd-up");
    h.key("cmd-2");
    assert_eq!(h.source(), "Heading\r\n------\r\n\r\nbody");
    h.key("cmd-3");
    assert_eq!(h.source(), "### Heading\r\n\r\nbody");
    h.key("cmd-0");
    assert_eq!(h.source(), "Heading\r\n\r\nbody");
    h.key("cmd-down");
    h.act("rule");
    assert!(h.source().contains("body\n\n---\n"));
    h.apply(|ed, _, _| assert_eq!(ed.doc.index.lines[4].kind, milktown::markdown::Kind::Rule));
    h.pass("setext_level_conversion_and_rule_isolation");
    h.key("cmd-a");
    h.text("Example\n```rust\nx\n```\nend");
    h.key("cmd-a");
    h.act("code-block");
    assert_eq!(h.source(), "````\nExample\n```rust\nx\n```\nend\n````");
    h.act("code-block");
    assert_eq!(h.source(), "Example\n```rust\nx\n```\nend");
    h.key("cmd-a");
    h.text("$$x^2 - 1$$");
    h.act("math-block");
    assert_eq!(h.source(), "x^2 - 1");
    h.pass("nested_code_fence_and_single_line_formula_toggle");
    h.key("cmd-a");
    h.text("a **one\r\ntwo** and end");
    h.act("goto:11");
    h.key("cmd-b");
    assert_eq!(h.source(), "a one\r\ntwo and end");
    h.key("cmd-z");
    h.act("set:preserve:false");
    assert_eq!(h.apply(|ed, _, _| ed.page.rows.len()), 1);
    h.act("set:preserve:true");
    assert_eq!(h.apply(|ed, _, _| ed.page.rows.len()), 2);
    h.key("cmd-a");
    h.text("```rust\nlet a=1;\nlet b=2;");
    h.act("code-block");
    assert_eq!(h.source(), "let a=1;\nlet b=2;");
    h.pass("multiline_bold_soft_breaks_and_unclosed_code");
    h.key("cmd-a");
    h.text("See [entry](old.md)");
    h.act("goto:7");
    h.act("edit-link");
    h.text("目录");
    h.key("tab");
    h.text("新 文件.md");
    h.key("enter");
    assert_eq!(h.source(), "See [目录](新%20文件.md)");
    h.act("copy-link");
    assert_eq!(mac::call("paste", json!({}))["text"], "新%20文件.md");
    h.act("unlink");
    assert_eq!(h.source(), "See 目录");
    h.key("cmd-z");
    assert_eq!(h.source(), "See [目录](新%20文件.md)");
    h.pass("edit_copy_and_remove_link");
    h.key("cmd-a");
    h.key("backspace");
    mac::clipboard("https://example.invalid/a(2).png?w=320", None);
    h.key("cmd-ctrl-i");
    h.text("海鸥");
    assert_eq!(
        h.source(),
        "![海鸥](https://example.invalid/a%282%29.png?w=320)"
    );
    h.key("cmd-a");
    h.text("海边笔记");
    h.key("cmd-a");
    mac::clipboard("https://example.invalid/notes", None);
    h.key("cmd-k");
    assert_eq!(h.source(), "[海边笔记](https://example.invalid/notes)");
    mac::clipboard("unrelated", None);
    h.pass("image_and_link_fill_url_from_pasteboard");
    h.key("cmd-a");
    h.text("![海鸥](view.png \"A & B\")");
    h.act("syntax-menu");
    h.key("down");
    h.key("enter");
    assert_eq!(
        h.source(),
        "<img src=\"view.png\" alt=\"海鸥\" title=\"A &amp; B\" />"
    );
    h.act("image-html");
    h.act("image-markdown");
    assert_eq!(h.source(), "![海鸥](view.png \"A & B\")");
    h.pass("explicit_image_format_menu_round_trip_title");
    h.key("cmd-a");
    h.text("## 笔记\n- [x] **晴天**\n> 引用\n结尾");
    h.key("cmd-a");
    h.key("cmd-0");
    assert_eq!(h.source(), "笔记\n**晴天**\n引用\n结尾");
    h.key("cmd-z");
    assert_eq!(h.source(), "## 笔记\n- [x] **晴天**\n> 引用\n结尾");
    h.pass("paragraph_command_removes_block_markers_preserves_inline_undo");
    h.key("cmd-a");
    h.text("test");
    h.act("more-menu");
    h.key("right");
    h.key("down");
    h.key("left");
    h.key("right");
    h.key("down");
    h.key("enter");
    assert!(h.source().contains("```"), "{}", h.source());
    h.key("cmd-z");
    assert_eq!(h.source(), "test");
    h.act("more-menu");
    h.key("right");
    h.key("escape");
    h.key("escape");
    h.text("!");
    assert_eq!(h.source(), "test!");
    h.pass("nested_popup_keyboard_submenu_and_escape_do_not_move_caret");
    h.key("cmd-a");
    h.text("a **bar** z");
    h.act("goto:5");
    h.act("select-style");
    assert_eq!(h.selected(), "**bar**");
    h.act("delete-style");
    assert_eq!(h.source(), "a  z");
    h.key("cmd-z");
    assert_eq!(h.source(), "a **bar** z");
    h.key("cmd-a");
    h.text("hello");
    h.key("cmd-2");
    assert_eq!(h.source(), "## hello");
    h.key("cmd-0");
    assert_eq!(h.source(), "hello");
    h.key("cmd-a");
    h.act("html-block");
    assert_eq!(h.source(), "<div>\nhello\n</div>");
    h.pass("style_range_heading_and_html_block");
    h.key("cmd-a");
    h.text("# First\n\n## Second\n\n### Third\n\n# Fourth");
    h.key("cmd-up");
    h.act("outline-popover");
    h.key("down");
    h.key("enter");
    assert_eq!(h.apply(|ed, _, _| ed.doc.cursor()), 12);
    h.act("outline");
    h.act("side-collapse");
    h.act("side:1");
    assert_eq!(
        h.apply(|ed, _, _| ed.doc.cursor()),
        h.source().find("Fourth").unwrap()
    );
    h.act("flat-outline");
    h.act("side:1");
    assert_eq!(h.apply(|ed, _, _| ed.doc.cursor()), 12);
    h.act("fold-outline");
    h.act("sidebar");
    h.pass("outline_popover_navigation_and_folding");
    h.key("cmd-a");
    h.text("`qwxzqzjlp` 🍎 [Apple](https://qwxzqzjlp.test)\r\n\r\nApple qwxzqzjlp.");
    let result = mac::call("spell", json!({"text":"Apple qwxzqzjlp.","grammar":false}));
    assert!(result.is_array());
    if result.as_array().is_some_and(|items| !items.is_empty()) {
        h.key("cmd-up");
        h.key("cmd-;");
        let deadline = Instant::now() + Duration::from_secs(6);
        while h.selected().is_empty() && Instant::now() < deadline {
            mac::call("pump", json!({"seconds":0.02}));
            h.apply(|ed, w, cx| ed.tick(w, cx));
            h.draw();
        }
        assert_eq!(h.selected(), "qwxzqzjlp");
        assert_eq!(
            h.apply(|ed, _, _| ed.doc.sel.range().start),
            h.source().rfind("qwxzqzjlp").unwrap()
        );
        h.act("ignore-word");
        h.key("cmd-up");
        h.key("cmd-;");
        for _ in 0..16 {
            mac::call("pump", json!({"seconds":0.02}));
            h.apply(|ed, w, cx| ed.tick(w, cx));
        }
        assert!(h.selected().is_empty());
        let second = mac::call("spell", json!({"text":"Apple qwxzqzjlp.","grammar":false}));
        assert_eq!(
            result, second,
            "Ignoring in one document must not affect other windows"
        );
        h.pass("spelling_navigates_prose_and_scopes_ignored_words_to_document");
    } else {
        println!(
            "test interaction::spelling_navigates_prose_and_scopes_ignored_words_to_document ... ignored"
        );
    }
    h.pass("spell_checker_range_dispatch");
    h.act("textReplacement");
    h.key("cmd-a");
    h.text("```md\nword\n```");
    h.act("goto:10");
    h.text(" ");
    assert!(h.source().contains("word "));
    h.act("textReplacement");
    h.pass("code_excludes_typing_substitutions");
    h.act("bottom-doc");
    h.key("cmd-a");
    h.key("cmd-a");
    let code = "```rust\nfn main() {}\n```\n\n";
    h.text(code);
    h.act(&format!("goto:{}", code.find('}').unwrap()));
    h.key("enter");
    assert_eq!(h.source(), "```rust\nfn main() {\n    \n}\n```\n\n");
    h.key("cmd-z");
    assert_eq!(h.source(), code);
    h.act("bottom-doc");
    h.key("cmd-a");
    let code = "```rust\nfn main() {\nlet a = 1;\n}\n```\n\n";
    h.text(code);
    h.act(&format!("goto:{}", code.find("let").unwrap()));
    h.key("cmd-l");
    h.act("set:codeAutoTab:true");
    h.key("shift-tab");
    assert_eq!(h.selected(), "    let a = 1;");
    h.key("cmd-z");
    assert_eq!(h.source(), code);
    h.act("set:codeAutoTab:false");
    h.act("bottom-doc");
    h.key("cmd-a");
    h.text("```python\nif x:\n```\n\nend");
    h.act("goto:15");
    h.key("enter");
    assert!(h.source().contains("if x:\n    \n```"));
    h.act("bottom-doc");
    h.key("cmd-a");
    h.text("```rust\n  // {\n```\n\nend");
    h.act("goto:14");
    h.key("enter");
    assert!(h.source().contains("// {\n  \n```"));
    h.act("bottom-doc");
    h.key("cmd-a");
    h.text("```rust\nlet s = \"{\n```\n\nend");
    let position = h.source().find('{').unwrap() + 1;
    h.act(&format!("goto:{position}"));
    h.key("enter");
    assert!(h.source().contains("= \"{\n\n```"));
    h.act("bottom-doc");
    h.pass("newlines_in_code_comment_string_and_selected_indent");
    h.key("cmd-a");
    h.text("Here `ab`.");
    h.act("set:smartMode:Input");
    h.act("set:smartQuotes:true");
    h.act("set:smartDash:true");
    h.act("goto:7");
    h.text("-");
    h.text("-");
    h.text("\"");
    assert_eq!(h.source(), "Here `a--\"b`.");
    h.act("bottom-doc");
    h.text("-");
    h.text("-");
    assert!(h.source().ends_with("—"));
    h.act("set:smartQuotes:false");
    h.act("set:smartDash:false");
    h.pass("inline_code_preserves_literal_quotes_and_hyphens");
    let path = home.join("sample.md");
    let bytes = "\u{feff}# 测试\r\n\r\nBody  \r\n~~struck~~\n";
    fs::write(&path, bytes)?;
    h.act(&format!("open:{}", path.display()));
    h.act("secondary");
    h.key("cmd-s");
    assert_eq!(fs::read(&path)?, bytes.as_bytes());
    h.key("cmd-down");
    h.text("line");
    h.apply(|ed, w, cx| {
        ed.doc.last_edit = Instant::now() - Duration::from_secs(2);
        ed.tick(w, cx)
    });
    if fs::read_to_string(&path)? == bytes {
        std::thread::sleep(Duration::from_millis(740));
        h.apply(|ed, w, cx| ed.tick(w, cx))
    }
    assert_eq!(fs::read_to_string(&path)?, format!("{bytes}line"));
    h.pass("unchanged_bytes_and_autosave");
    h.text("!");
    fs::write(&path, "External\n")?;
    h.key("cmd-s");
    assert_eq!(fs::read_to_string(&path)?, "External\n");
    h.key("escape");
    h.act("reload");
    h.key("enter");
    assert_eq!(h.source(), "External\n");
    h.pass("external_edit_conflict");
    for theme in milktown::settings::THEMES {
        h.act(&format!("theme:{theme}"));
        assert_eq!(h.apply(|ed, _, _| ed.theme.name.clone()), theme);
    }
    h.pass("six_builtin_themes");
    h.key("cmd-a");
    let grid = include_str!("../fixtures/table.md");
    h.text(grid);
    h.key("cmd-up");
    for (theme, row, width) in [
        ("Newsprint", 32., 0.),
        ("Pixyll", 45., 2.),
        ("Gothic", 37., 1.),
        ("Night", 37., 1.),
        ("GitHub", 37., 1.),
        ("Whitey", 40., 1.),
    ] {
        h.act(&format!("theme:{theme}"));
        h.apply(|ed, _, _| {
            let table = ed.theme.table();
            assert_eq!(table.horizontal[1].map_or(0., |v| v.0), width);
            let y = ed.page.positions[0];
            assert!((ed.page.positions[2] - y - row).abs() < 0.1);
            for cell in ed
                .page
                .rows
                .iter()
                .filter(|r| r.logical == 0 || (2..=4).contains(&r.logical))
            {
                let p = cell.range().start + 1;
                assert_eq!(
                    ed.page.hit(cell.x_at(p), cell.rect.y + 2.),
                    p,
                    "{theme} cell {}",
                    cell.projection.text
                );
            }
        });
    }
    assert_eq!(h.source(), grid);
    h.pass("theme_table_dividers_and_editable_cell_hit_geometry");
    h.key("cmd-a");
    h.key("backspace");
    h.act("set:smartMode:Input");
    h.act("set:smartDash:true");
    for _ in 0..3 {
        h.text("-");
    }
    h.key("enter");
    assert_eq!(h.source(), "---\n\n---\n");
    h.text("title: 邮票");
    h.key("cmd-down");
    h.text("# Post");
    let front = "---\ntitle: 邮票\n---\n# Post";
    assert_eq!(h.source(), front);
    h.apply(|ed, _, _| {
        let rows = &ed.page.rows;
        assert!(rows.iter().any(|r| r.projection.text == "title: 邮票"));
        assert!(!rows.iter().any(|r| r.projection.text == "---"));
    });
    h.act("yaml");
    assert_eq!(h.apply(|ed, _, _| ed.doc.cursor()), 4);
    h.act("source");
    assert_eq!(h.source(), front);
    h.apply(|ed, _, _| {
        assert_eq!(
            ed.page
                .rows
                .iter()
                .filter(|r| r.projection.text == "---")
                .count(),
            2
        )
    });
    h.act("source");
    h.act("set:smartDash:false");
    h.pass("yaml_front_matter_from_three_dashes_hidden_boundaries_and_source_view");
    h.key("cmd-a");
    let text = "office first fluffy affine fi e\u{301} 唱歌 👩‍👧‍👧🇨🇳🧑🏽‍🏫 last界";
    h.text(text);
    h.key("cmd-up");
    for theme in milktown::settings::THEMES {
        h.act(&format!("theme:{theme}"));
        h.apply(|ed, _, _| {
            use unicode_segmentation::UnicodeSegmentation;
            for (byte, segment) in text.grapheme_indices(true) {
                let start = ed.page.caret(byte);
                let end = ed.page.caret(byte + segment.len());
                let w = end.x - start.x;
                assert!(
                    w > 0.,
                    "{theme}: missing caret advance for {segment} at {byte}"
                );
                assert_eq!(
                    ed.page.hit(start.x + w * 0.2, start.y + 1.),
                    byte,
                    "{theme}: left of {segment}"
                );
                assert_eq!(
                    ed.page.hit(start.x + w * 0.8, start.y + 1.),
                    byte + segment.len(),
                    "{theme}: right of {segment}"
                );
            }
        });
    }
    h.act("theme:Newsprint");
    let rect = h.apply(|ed, _, _| ed.page.caret(2));
    h.click(rect.x, rect.y + 39., false);
    h.text("x");
    assert_eq!(h.source(), format!("ofx{}", &text[2..]));
    h.key("cmd-z");
    assert_eq!(h.source(), text);
    h.pass("ligatures_last_cjk_glyph_emoji_and_decomposed_grapheme_mouse_insertion");
    h.key("cmd-a");
    let heading = "# Straße ıstanbul 雨季\n\n## a second heading\n\n正文";
    h.text(heading);
    h.act("theme:Gothic");
    h.apply(|ed, _, _| {
        let row = &ed.page.rows[0];
        assert_eq!(row.projection.text, "STRASSE ISTANBUL 雨季");
        assert!((row.rect.x * 2. + row.rect.w - ed.page.width).abs() < 1.);
        let offset = heading.find("ıstanbul").unwrap();
        let place = ed.page.caret(offset);
        assert_eq!(ed.page.hit(place.x, place.y + 2.), offset);
        assert!(ed.theme.css().contains("text-transform:uppercase"));
    });
    h.act("source");
    assert_eq!(h.source(), heading);
    h.apply(|ed, _, _| assert_eq!(ed.page.rows[0].projection.text, "# Straße ıstanbul 雨季"));
    h.act("source");
    h.pass("gothic_unicode_heading_caret_and_raw_source");
    h.key("cmd-a");
    let passage = format!(
        "{}\n\n{}",
        "There are several spaces in a line. ".repeat(14),
        "秋水长天森林如画".repeat(22)
    );
    h.text(&passage);
    h.act("theme:Whitey");
    let point = h.apply(|ed, _, _| {
        let full_width = ed.page.width - 2. * ed.page.rows[0].rect.x;
        for row in [
            ed.page.rows.first().unwrap(),
            ed.page.rows.iter().find(|r| r.logical == 2).unwrap(),
        ] {
            let at = row.projection.text.trim_end().len();
            let end = row.projection.source_at(at) + row.base;
            assert!((row.x_at(end) - row.rect.x - full_width).abs() < 1.);
            let mark = row.base
                + row
                    .projection
                    .source_at(row.projection.text.char_indices().nth(20).unwrap().0);
            assert_eq!(row.offset(row.x_at(mark)), mark);
        }
        let row = &ed.page.rows[0];
        let index = passage.find("in a line").unwrap();
        (row.x_at(index), row.rect.y + 39., index)
    });
    h.click(point.0, point.1, false);
    assert_eq!(h.apply(|ed, _, _| ed.doc.cursor()), point.2);
    h.text("新");
    h.key("cmd-z");
    assert_eq!(h.source(), passage);
    h.pass("whitey_justification_latin_cjk_point_selection_and_undo");
    h.act("theme:GitHub");
    h.key("cmd-a");
    h.text("文章 **示例**");
    h.key("cmd-a");
    h.key("cmd-c");
    let clipboard = mac::call("paste", json!({}));
    assert_eq!(clipboard["ours"], true, "{clipboard}");
    assert_eq!(clipboard["text"], "文章 示例");
    assert_eq!(clipboard["markdown"], "文章 **示例**");
    assert!(
        clipboard["html"]
            .as_str()
            .unwrap()
            .contains("<strong>示例</strong>")
    );
    h.key("cmd-x");
    assert_eq!(h.source(), "");
    h.key("cmd-v");
    assert_eq!(h.source(), "文章 **示例**");
    h.key("cmd-f");
    h.key("cmd-a");
    h.key("cmd-x");
    h.key("cmd-v");
    h.key("escape");
    assert_eq!(h.source(), "文章 **示例**");
    h.pass("private_clipboard_cut_and_rich_copy");
    h.key("cmd-a");
    h.key("cmd-c");
    h.key("cmd-shift-v");
    assert_eq!(h.source(), "文章 示例");
    h.key("cmd-z");
    h.key("cmd-a");
    h.act("set:copySource:true");
    h.key("cmd-c");
    let clipboard = mac::call("paste", json!({}));
    assert_eq!(clipboard["text"], "文章 **示例**");
    assert!(clipboard["html"].as_str().unwrap().contains("<strong>"));
    h.act("set:copySource:false");
    h.pass("clipboard_source_preference_preserves_html");
    h.key("cmd-a");
    h.text("令 $x+y$ 等于 **结果**");
    h.key("cmd-a");
    h.act("copy-word");
    for _ in 0..130 {
        mac::call("pump", json!({"seconds":0.02}));
        h.apply(|ed, w, cx| ed.tick(w, cx));
        if mac::call("paste", json!({}))["html"]
            .as_str()
            .unwrap()
            .contains("mjx-container")
        {
            break;
        }
    }
    let board = mac::call("paste", json!({}));
    let html = board["html"].as_str().unwrap();
    assert!(
        html.contains("mjx-container")
            && html.contains("font-weight")
            && !html.contains("data-mt="),
        "{html}"
    );
    assert_eq!(board["markdown"], "令 $x+y$ 等于 **结果**");
    h.act("copy-word");
    mac::clipboard("newer", None);
    for _ in 0..32 {
        mac::call("pump", json!({"seconds":0.02}));
        h.apply(|ed, w, cx| ed.tick(w, cx));
    }
    assert_eq!(mac::call("paste", json!({}))["text"], "newer");
    h.pass("word_clipboard_math_and_newer_copy_wins");
    h.key("cmd-a");
    h.text("There is $x^2$ here");
    h.act("goto:11");
    h.act("copy-tex");
    assert_eq!(mac::call("paste", json!({}))["text"], "x^2");
    h.key("cmd-a");
    h.text("$$\r\n\\int_1^2 f(t) dt\r\n$$");
    h.act("goto:8");
    h.act("copy-tex");
    assert_eq!(mac::call("paste", json!({}))["text"], "\\int_1^2 f(t) dt");
    h.pass("copy_inline_and_block_tex");
    let macro_doc = r"$$
\newcommand{\rain}[1]{\frac{1}{#1}}
$$

A $\rain{z}$ cell.";
    h.key("cmd-a");
    h.text(macro_doc);
    h.act(&format!("goto:{}", macro_doc.rfind("rain").unwrap()));
    h.act("copy-tex");
    assert_eq!(mac::call("paste", json!({}))["text"], r"\rain{z}");
    h.act("copy-mathml");
    let deadline = Instant::now() + Duration::from_secs(8);
    loop {
        mac::call("pump", json!({"seconds":0.03}));
        h.apply(|ed, w, cx| ed.tick(w, cx));
        let clip = mac::call("paste", json!({}));
        if clip["text"].as_str().is_some_and(|s| s.contains("<mfrac")) {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "No MathML fraction copied: {clip}"
        );
    }
    h.act("copy-mathml");
    mac::clipboard("latest", None);
    for _ in 0..18 {
        mac::call("pump", json!({"seconds":0.02}));
        h.apply(|ed, w, cx| ed.tick(w, cx));
    }
    assert_eq!(mac::call("paste", json!({}))["text"], "latest");
    assert_eq!(h.source(), macro_doc);
    h.pass("mathml_resolves_previous_macro_and_honors_newer_clipboard");
    let image = home.join("纸 鸢#1.png");
    image::RgbaImage::from_pixel(180, 100, image::Rgba([21, 56, 89, 255])).save(&image)?;
    let nested = home.join("media/sample");
    let rule = "---\ntitle: 纸鸢\ntypora-copy-images-to: './media/${filename}'\n---\n\n";
    h.key("cmd-a");
    h.text(rule);
    for _ in 0..2 {
        h.apply(|ed, w, cx| ed.insert_file(&image, w, cx));
        h.draw();
        h.key("enter");
    }
    assert_eq!(fs::read(nested.join("纸 鸢#1.png"))?, fs::read(&image)?);
    assert_eq!(fs::read(nested.join("纸 鸢#1-1.png"))?, fs::read(&image)?);
    assert!(h.source().contains("media/sample/纸%20鸢%231-1.png"));
    h.act(&format!("goto:{}", rule.len() + 2));
    h.act("copy-file-image");
    assert_eq!(mac::call("paste", json!({}))["image"], true);
    h.key("cmd-down");
    h.key("cmd-v");
    assert!(h.source().contains("media/sample/image-"), "{}", h.source());
    let before = h.source();
    h.act("image-global");
    assert!(!h.source().contains("typora-copy-images-to:"));
    assert!(h.source().starts_with("---\ntitle: 纸鸢\n---"));
    h.key("cmd-z");
    assert_eq!(h.source(), before);
    h.pass("document_copy_rule_for_insert_clipboard_conflicting_name_and_global_reset");
    let text = "---\ntitle: 纸鸢\n  typora-copy-images-to: nested\n---\n\nline";
    h.key("cmd-a");
    h.text(text);
    h.apply(|ed, _, _| {
        ed.doc.select(milktown::document::Selection {
            anchor: text.len(),
            head: text.len() - 4,
        });
        ed.set_copy_folder(&home.join("test folder"));
        assert!(ed.doc.sel.head < ed.doc.sel.anchor);
    });
    assert_eq!(h.selected(), "line");
    assert!(
        h.source()
            .contains("typora-copy-images-to: \"test folder\"")
    );
    assert!(h.source().contains("  typora-copy-images-to: nested"));
    h.key("cmd-z");
    assert_eq!(h.source(), text);
    h.pass("set_document_image_directory_preserves_selection_and_nested_fields");
    let isolated = home.join("other-folder");
    fs::create_dir(&isolated)?;
    let redirect = home.join("redirect");
    std::os::unix::fs::symlink(&isolated, &redirect)?;
    h.key("cmd-a");
    h.text("---\ntypora-copy-images-to: redirect\n---\n");
    h.apply(|ed, w, cx| ed.insert_file(&image, w, cx));
    h.draw();
    h.key("escape");
    assert_eq!(fs::read_dir(isolated)?.count(), 0);
    assert!(h.source().contains("](纸%20鸢%231.png)"));
    h.pass("document_image_rule_cannot_silently_follow_linked_destination");
    h.key("cmd-a");
    h.apply(|ed, w, cx| ed.insert_file(&image, w, cx));
    h.draw();
    assert!(h.source().contains("纸%20鸢%231.png"));
    h.act("image-zoom:50");
    assert_eq!(
        milktown::markdown::image_size(&h.source(), (180., 100.), 800.),
        (90., 50.)
    );
    assert!(h.source().contains("zoom:50%"));
    h.act("image-delete");
    assert!(h.source().is_empty() && image.is_file());
    h.key("cmd-z");
    h.pass("scale_image_and_remove_without_deleting_file");
    h.act("image-size");
    h.key("enter");
    assert!(h.source().contains("width:50%"));
    assert_eq!(
        milktown::markdown::image_size(&h.source(), (180., 100.), 800.),
        (400., 400. / 1.8)
    );
    h.act("image-syntax");
    assert!(h.source().starts_with("![纸 鸢#1.png]"));
    let original = h.source();
    h.text(&format!(
        "\n\n<img src=\"纸%20鸢%231.png\" alt=\"纸鸢\" />\n\n{original}"
    ));
    let second = home.join("第二张.png");
    fs::write(&second, "occupied")?;
    h.apply(|ed, w, cx| ed.transfer_images("image-rename", &second, w, cx));
    assert!(image.exists());
    assert_eq!(fs::read_to_string(&second)?, "occupied");
    let moved = home.join("新文件名.png");
    h.apply(|ed, w, cx| ed.transfer_images("image-rename", &moved, w, cx));
    h.draw();
    assert!(!image.exists() && moved.exists());
    assert_eq!(h.source().matches("新文件名.png").count(), 3);
    let dir = home.join("图片");
    fs::create_dir(&dir)?;
    h.apply(|ed, w, cx| ed.transfer_images("image-all", &dir, w, cx));
    h.draw();
    assert_eq!(fs::read_dir(&dir)?.count(), 1);
    assert_eq!(h.source().matches("图片/新文件名.png").count(), 3);
    h.apply(|ed, _, _| ed.set_image_root(&home));
    assert!(h.source().contains("typora-root-url: \".\""));
    let body = milktown::export::body(&h.source(), &Prefs::default(), Some(&path), true);
    assert_eq!(body.matches("data:image/png;base64,").count(), 3);
    h.pass("image_move_copy_resize_root_embedding");
    h.act("copy-file-image");
    let jpg = mac::call("paste", json!({}));
    assert_eq!(jpg["image"], true);
    h.key("cmd-down");
    h.key("enter");
    h.key("cmd-v");
    assert!(h.source().contains("sample.assets/image-") && h.source().ends_with(".png)"));
    let pasted = fs::read_dir(home.join("sample.assets"))?
        .next()
        .unwrap()?
        .path();
    assert_eq!(image::image_dimensions(&pasted)?, (180, 100));
    h.pass("image_copy_and_native_paste");
    let one = home.join("ocean trip.png");
    fs::copy(&pasted, &one)?;
    h.key("cmd-a");
    h.text("![one](ocean trip.png \"photo title\")\n\n![two][sea] ![three][sea]\n\n<img src=\"ocean%20trip.png\" alt=\"four\" />\n\n[sea]: <ocean trip.png>  \"Sea\"\n\n`![demo](ocean trip.png)`\n");
    h.act("goto:4");
    let new = home.join("改名.png");
    h.apply(|ed, w, cx| ed.transfer_images("image-rename", &new, w, cx));
    h.draw();
    let doc = h.source();
    assert!(new.exists() && !one.exists(), "{doc}");
    assert_eq!(doc.matches("改名.png").count(), 3, "{doc}");
    assert!(
        doc.contains("\"photo title\"")
            && doc.contains("  \"Sea\"")
            && doc.contains("`![demo](ocean trip.png)`")
    );
    let html = milktown::export::body(&doc, &Prefs::default(), Some(&path), true);
    assert_eq!(html.matches("data:image/png;base64,").count(), 4);
    h.pass("rename_image_across_reference_html_and_unescaped_paths");
    remote_images(&mut h, &home, &pasted)?;
    inspect_theme(&mut h);
    let dir = home.join("Themes");
    fs::create_dir(&dir)?;
    fs::write(
        dir.join("local.css"),
        ":root { --text-color: #29324c } #write { font-size: 19px; }",
    )?;
    fs::write(
        dir.join("Ocean.css"),
        "@import 'local.css'; #write p {line-height:calc(1.6em + 1px)} h1{font-size:2.4em}",
    )?;
    h.act("theme:Ocean");
    h.apply(|ed, w, cx| ed.tick(w, cx));
    h.act("theme:GitHub");
    for _ in 0..12 {
        mac::call("pump", json!({"seconds":0.02}));
        h.apply(|ed, w, cx| ed.tick(w, cx));
        h.draw()
    }
    assert_eq!(h.apply(|ed, _, _| ed.theme.size), 16.);
    h.act("theme:Ocean");
    for _ in 0..80 {
        mac::call("pump", json!({"seconds":0.02}));
        h.apply(|ed, w, cx| ed.tick(w, cx));
        h.draw();
        if h.apply(|ed, _, _| !ed.theme.headers.is_empty()) {
            break;
        }
    }
    h.apply(|ed, _, _| {
        assert_eq!(ed.theme.size, 19.);
        assert_eq!(ed.theme.fg, 0x29324c);
        assert_eq!(ed.theme.headers.len(), 6);
        assert!((ed.theme.leading * 19. - 31.4).abs() < 0.01);
    });
    h.pass("local_stylesheets_and_stale_measurements");
    let font_dir = dir.join("fonts");
    fs::create_dir(&font_dir)?;
    fs::copy(
        mac::resources().join("vendor/type/PT Serif-400-normal.woff2"),
        font_dir.join("Body 1.woff2"),
    )?;
    fs::write(
        font_dir.join("faces.css"),
        "@font-face{font-family:ReaderFace;src:url('./Body%201.woff2') format('woff2')}",
    )?;
    fs::write(home.join("outside.css"), "#write{font-size:60px}")?;
    let before = h.source();
    fs::write(
        dir.join("local.css"),
        "@import '../outside.css'; @import url('fonts/faces.css'); #write {font-size:20px;font-family:ReaderFace,serif;} ol ol{list-style-type:lower-roman} ul{padding-left:36px} ul ul{padding-left:28px} ul ul ul{padding-left:24px} ol{padding-left:44px} ol ol{padding-left:27px} ol ol ol{padding-left:21px} p code{font-family:Courier;font-size:15px;padding:2px 7px 1px 3px;border:2px solid #658877;color:#713780;border-radius:6px} mark{background:#FFF7CF;padding:1px 6px} a{text-decoration:underline} ul>li+li{margin-top:14px} .task-list-done{color:#888;text-decoration:line-through} th{background:#baffde;text-transform:uppercase}td{border:none;padding:5px 9px}tbody tr:nth-child(2n){background:#dbeeff}",
    )?;
    let deadline = Instant::now() + Duration::from_secs(4);
    while Instant::now() < deadline {
        mac::call("pump", json!({"seconds":0.03}));
        h.apply(|ed, w, cx| ed.tick(w, cx));
        h.draw();
        if h.apply(|ed, _, _| ed.theme.size == 20. && !ed.theme.headers.is_empty()) {
            break;
        }
    }
    h.apply(|ed, _, _| {
        assert_eq!(ed.theme.size, 20.);
        assert_eq!(ed.theme.body, "PT Serif");
        assert_eq!(ed.theme.ordered[1], "lower-roman");
        assert_eq!(ed.theme.inline_face, "Courier");
        let code = &ed.theme.inline_code;
        assert_eq!((code.scale, code.left, code.right), (0.75, 0.25, 0.45));
        assert_eq!(
            (code.border, code.edge, code.fg, code.radius),
            (2., 0x658877, Some(0x713780), 6.)
        );
        assert_eq!(ed.theme.mark, 0xfff7cf);
        assert!((ed.theme.highlight.left - 0.3).abs() < 0.01);
        assert!(ed.theme.link_underline);
        let table = ed.theme.table();
        assert_eq!(table.header, 0xbaffde);
        assert_eq!(table.alternate, 0xdbeeff);
        assert!(table.uppercase[0] && !table.uppercase[1]);
        assert_eq!(table.rule, None);
        assert_eq!((table.padding_x, table.padding_y), (9., 5.));
        assert!(ed.theme.task_strike);
        assert_eq!(ed.theme.task_color, Some(0x888888));
        assert!(!ed.theme.custom_css.contains("60px"));
        assert!(ed.theme.css().contains("data:font/woff2;base64,d09GMg"));
    });
    assert_eq!(h.source(), before);
    h.pass("theme_hot_reload_font_alias_and_import_scope");
    h.key("cmd-a");
    h.text("- Apple\n- Pear\n  - Orange\n    - Melon\n\n1. Lemon\n   1. Lime\n      1. Grapefruit\n\n- Banana\n  1. Peach\n     - Cherry\n\nEnd");
    for scale in [1., 1.1] {
        if scale > 1. {
            h.act("zoom-in");
        }
        h.apply(|ed, w, _| {
            let x = |id: usize| {
                ed.page
                    .rows
                    .iter()
                    .find(|r| r.logical == id)
                    .unwrap()
                    .rect
                    .x
                    - ed.page.first_x
            };
            for (id, want) in [
                (0, 36.),
                (1, 36.),
                (2, 64.),
                (3, 88.),
                (5, 44.),
                (6, 71.),
                (7, 92.),
                (9, 36.),
                (10, 63.),
                (11, 87.),
            ] {
                let actual = x(id);
                assert!(
                    (actual - want * scale).abs() <= 0.5,
                    "list {id} {actual} expected {}",
                    want * scale
                );
            }
            assert!((ed.theme.lists[0].sibling * 20. - 14.).abs() < 0.1);
            let r = &ed.page.rows;
            assert!((r[1].rect.y - r[0].rect.bottom() - 14. * scale).abs() < 0.5);
            layout_parity(ed, w);
        });
    }
    h.act("actual");
    h.key("cmd-z");
    assert_eq!(h.source(), before);
    h.pass("custom_css_three_list_depths_ordered_indent_and_sibling_gap_at_zoom");
    numbering(&mut h, &dir)?;
    toc_levels(&mut h, &dir)?;
    h.act("theme:GitHub");
    h.apply(|ed, w, _| layout_parity(ed, w));
    h.pass("incremental_and_full_layout_match");
    h.key("cmd-s");
    version_comparison(&mut h, &home)?;
    failed_opens(&mut h, &home)?;
    let folder = home.join("搜寻");
    fs::create_dir_all(folder.join("稿件"))?;
    let first = folder.join("稿件/雨季手记.md");
    let second = folder.join("第二份.md");
    fs::write(&first, "# 雨季手记\n\n穿过树林。")?;
    fs::write(&second, "\u{FEFF}# 看海\r\n\r\n向东走，还有大海。")?;
    fs::write(folder.join(".hidden.md"), "大海")?;
    h.act(&format!("open:{}", folder.display()));
    h.key("cmd-shift-o");
    h.text("雨手");
    h.key("enter");
    assert_eq!(h.source(), "# 雨季手记\n\n穿过树林。");
    h.key("cmd-shift-f");
    h.text("大海");
    h.key("enter");
    assert_eq!(h.source(), "# 看海\r\n\r\n向东走，还有大海。");
    assert_eq!(
        h.apply(|ed, _, _| ed.doc.cursor()),
        h.source().find("大海").unwrap()
    );
    h.act("sidebar");
    h.pass("quick_open_folder_search_bom_offsets");
    let legacy = folder.join("utf16.md");
    let contents = "İ 🍃 纸飞机\r\n\r\n日落时分";
    fs::write(
        &legacy,
        milktown::storage::encode_text(&format!("\u{feff}{contents}"), "UTF-16LE")?,
    )?;
    h.key("cmd-shift-f");
    h.text("纸飞机");
    h.key("enter");
    assert_eq!(h.source(), contents);
    assert_eq!(
        h.apply(|ed, _, _| ed.doc.cursor()),
        contents.find("纸飞机").unwrap()
    );
    h.act("sidebar");
    h.pass("folder_search_utf16_expanding_lowercase");
    h.key("cmd-a");
    let unsaved = "Oceanic42 ocean42 🐳 Ocean42 Ocean77X Ocean88";
    h.text(unsaved);
    h.key("cmd-shift-f");
    h.act("folder-case");
    h.act("folder-words");
    h.act("folder-regex");
    h.text("(");
    h.key("enter");
    assert_eq!(h.source(), unsaved);
    h.key("cmd-a");
    h.text(r"Ocean\d+");
    h.act("side:1");
    assert_eq!(
        h.apply(|ed, _, _| ed.doc.cursor()),
        unsaved.find("Ocean88").unwrap()
    );
    h.key("cmd-shift-f");
    h.text(r"Ocean\d+");
    h.key("enter");
    assert_eq!(
        h.apply(|ed, _, _| ed.doc.cursor()),
        unsaved.find("Ocean42").unwrap()
    );
    h.key("cmd-shift-f");
    h.act("folder-regex");
    h.act("folder-case");
    h.act("folder-words");
    h.text("ocean");
    h.act("side:2");
    assert_eq!(
        h.apply(|ed, _, _| ed.doc.cursor()),
        unsaved.find("Ocean42").unwrap()
    );
    h.act("sidebar");
    h.pass("global_regex_case_words_duplicate_hits_and_unsaved_buffer");
    h.key("cmd-a");
    let grouped = "鲸鱼 🐳 鲸鱼\r\n第二行鲸鱼\r\n第三行鲸鱼\r\n第四行鲸鱼";
    h.text(grouped);
    h.key("cmd-shift-f");
    h.text("鲸鱼");
    h.click(82., 101., false);
    assert_eq!(
        h.apply(|ed, _, _| ed.doc.cursor()),
        grouped.match_indices("鲸鱼").nth(1).unwrap().0
    );
    // The second preview goes to the third hit, on the second matching line.
    h.click(78., 120., false);
    assert_eq!(
        h.apply(|ed, _, _| ed.doc.cursor()),
        grouped.match_indices("鲸鱼").nth(2).unwrap().0
    );
    h.click(74., 141., false);
    h.click(72., 161., false);
    assert_eq!(
        h.apply(|ed, _, _| ed.doc.cursor()),
        grouped.rfind("鲸鱼").unwrap()
    );
    h.key("cmd-shift-f");
    h.text("鲸鱼");
    h.click(16., 75., false);
    h.key("down");
    h.key("down");
    h.key("enter");
    assert_eq!(
        h.apply(|ed, _, _| ed.doc.cursor()),
        grouped.match_indices("鲸鱼").nth(1).unwrap().0
    );
    h.key("escape");
    h.act("sidebar");
    h.pass("folder_group_by_line_expand_collapse_keyboard_unicode");
    fs::write(
        folder.join("more.md"),
        "# Topic\n\ntext\n\n## Topic\n\nsecond",
    )?;
    h.key("cmd-a");
    h.text("[next](more#topic-1)");
    h.act("goto:3");
    h.act("open-link");
    assert_eq!(h.source(), "[next](more#topic-1)");
    h.key("escape");
    assert_eq!(h.apply(|ed, _, _| ed.doc.cursor()), 3);
    h.act("open-link");
    h.act("secondary");
    assert_eq!(
        h.apply(|ed, _, _| ed.doc.cursor()),
        h.source().rfind("Topic").unwrap()
    );
    assert!(h.source().contains("second"));
    assert!(fs::read_to_string(second)?.contains("大海"));
    h.pass("pending_link_navigation_and_duplicate_heading_ids");
    let note = folder.join("journal/小路 .md");
    h.key("cmd-a");
    h.text("[create](journal/小路%20)");
    h.act("goto:3");
    h.act("open-link");
    assert!(!note.exists());
    h.key("escape");
    assert!(!note.exists());
    h.act("open-link");
    fs::create_dir_all(note.parent().unwrap())?;
    fs::write(&note, "existing")?;
    h.act("accept");
    assert_eq!(fs::read_to_string(&note)?, "existing");
    assert!(h.source().starts_with("[create]"));
    h.key("cmd-a");
    h.text("[new](nested/new%20page.md)");
    h.act("goto:3");
    h.act("open-link");
    h.act("accept");
    let new_page = folder.join("nested/new page.md");
    assert_eq!(fs::read(&new_page)?, b"");
    h.act("secondary");
    assert_eq!(
        h.apply(|ed, _, _| ed.file.path.clone()),
        Some(new_page.canonicalize()?)
    );
    h.pass("missing_link_offers_creation_without_overwrite_or_lost_edits");
    h.apply(|ed, w, _| {
        use milktown::{
            document::Document,
            layout::{Modes, Typesetter},
            media::Media,
        };
        use unicode_segmentation::UnicodeSegmentation;
        let sample = "👩‍👧‍👧e\u{301}🇨🇳🧑🏽‍🏫🧭 ✨".repeat(38);
        let offsets = sample
            .grapheme_indices(true)
            .map(|(i, _)| i)
            .chain(std::iter::once(sample.len()))
            .collect::<Vec<_>>();
        let doc = Document::new(&sample);
        let mut media = Media::default();
        for width in [126., 180., 240., 360.] {
            let mut engine = Typesetter {
                doc: &doc,
                mode: Modes {
                    zoom: 1.,
                    ..Default::default()
                },
                media: &mut media,
                path: None,
                prefs: &ed.prefs,
                theme: &ed.theme,
                window: w,
            };
            let page = engine.build(width);
            assert!(page.rows.len() > 2);
            for row in page.rows {
                assert!(offsets.contains(&row.range().start));
                assert!(offsets.contains(&row.range().end));
                for x in 0..=(row.rect.w as i32 * 2 + 6) {
                    let hit = row.offset(row.rect.x + x as f32 / 2.);
                    assert!(
                        offsets.binary_search(&hit).is_ok(),
                        "hit halfway through a grapheme at byte {hit}, x={x}/2"
                    );
                }
            }
        }
    });
    h.pass("wrap_and_mouse_never_split_emoji_clusters");
    inline::check(&mut h);
    if let Some(movie) = std::env::var_os("MILKTOWN_CLIP") {
        use milktown::player::{Clip, Player};
        let target = home.join("彩条 test.mp4");
        fs::copy(movie, &target)?;
        h.key("cmd-a");
        h.apply(|ed, w, cx| ed.insert_file(&target, w, cx));
        h.draw();
        assert!(h.source().starts_with("<video src=\""));
        let (clip, base) = h.apply(|ed, _, _| (ed.page.clips[0].0.clone(), ed.file.path.clone()));
        assert_eq!(clip.tag, "video");
        assert!(
            Player::open(
                &Clip::parse("<audio src=\"https://example.invalid/example.mp3\"/>", 0).unwrap(),
                None,
                None,
                false,
                true
            )
            .is_none()
        );
        fs::write(
            home.join("zh CN.vtt"),
            include_bytes!("../fixtures/subtitles/zh CN.vtt"),
        )?;
        let mut media = clip.clone();
        let marked = Clip::parse(
            r#"<video src="sample.mp4"><track src="/zh%20CN.vtt" default /></video>"#,
            0,
        )
        .unwrap();
        media.tracks = marked.tracks;
        let mut player = Player::open(&media, base.as_deref(), Some(&home), false, true)
            .expect("local playback");
        assert!(player.captions.text().starts_with("窗外"));
        let start = Instant::now();
        for _ in 0..200 {
            mac::call("pump", json!({"seconds":0.02}));
            h.apply(|_, w, _| player.tick(w));
            if player.frame.is_some() && player.time > 0.1 || player.error.is_some() {
                break;
            }
        }
        assert!(
            player.ready && player.muted && player.duration > 1.0 && player.time > 0.,
            "elapsed {:?} time {} duration {} {:?}",
            start.elapsed(),
            player.time,
            player.duration,
            player.error
        );
        let first = player.frame.as_ref().expect("video frame");
        let size = first.size(0);
        assert!(size.width.0 >= 100 && size.height.0 > 50);
        assert!(
            first
                .as_bytes(0)
                .unwrap()
                .iter()
                .any(|&n| n != 255 && n != 0)
        );
        player.command("play-toggle", 0.0);
        assert!(!player.running);
        player.command("play-seek", 0.6);
        for _ in 0..45 {
            mac::call("pump", json!({"seconds":0.02}));
            h.apply(|_, w, _| player.tick(w));
            if (player.time / player.duration - 0.6).abs() < 0.02 {
                break;
            }
        }
        assert!(
            (player.time / player.duration - 0.6).abs() < 0.02,
            "seek {} / {}",
            player.time,
            player.duration
        );
        assert!(player.captions.text().starts_with("向后拖动"));
        h.pass("avplayer_displayed_subtitle_matches_real_seek_time");
        h.apply(|_, w, _| player.release(w));
        h.pass("avfoundation_bgra_frames_and_seek");
    }
    document_move(&mut h, &home, &moved)?;
    external_tools(&mut h, &home, &moved)?;
    tree_interaction(&mut h, &home)?;
    image_preferences(&mut h)?;
    markdown_preferences(&mut h)?;
    export_preferences(&mut h)?;
    code_preferences(&mut h)?;
    pairing_and_copy(&mut h)?;
    appearance_and_launch(&mut h)?;
    copy_presets(&mut h, &home, &moved)?;
    reload_banner(&mut h)?;
    layout_stability_and_table_wrap(&mut h)?;
    online_update_flow(&mut h, &home)?;
    if let Some(dir) = std::env::var_os("BB_THREAD_STORAGE") {
        fs::write(
            PathBuf::from(dir).join("interaction.json"),
            serde_json::to_vec_pretty(&h.checks)?,
        )?;
    }
    fs::remove_dir_all(home)?;
    Ok(())
}

fn numbering(h: &mut Harness, themes: &std::path::Path) -> anyhow::Result<()> {
    use milktown::layout::Picture;
    let before = h.source();
    let sample = include_str!("../fixtures/headings.md");
    fs::write(
        themes.join("Numbering.css"),
        include_str!("../fixtures/Numbering.css"),
    )?;
    h.key("cmd-a");
    h.text(sample);
    h.act("theme:Numbering");
    h.act("outline");
    for _ in 0..100 {
        mac::call("pump", json!({"seconds":0.02}));
        h.apply(|ed, w, cx| ed.tick(w, cx));
        h.draw();
        if h.apply(|ed, _, _| !ed.theme.headers.is_empty()) {
            break;
        }
    }
    let check = |h: &mut Harness, first: &str, last: &str| {
        h.apply(|ed, _, _| {
            let rows = &ed.page.rows;
            let find = |line| {
                &rows
                    .iter()
                    .find(|r| r.logical == line)
                    .unwrap()
                    .projection
                    .text
            };
            assert_eq!(find(2), first);
            assert_eq!(find(14), last);
        });
    };
    check(h, "I. 山间笔记", "2.1 Wind and Water");
    h.apply(|ed, w, _| {
        let first = ed.page.rows.iter().find(|r| r.logical == 2).unwrap();
        assert_eq!(
            first.offset(first.rect.x + 2.),
            sample.find("山间").unwrap()
        );
        assert!(first.x_at(sample.find("山间").unwrap()) > first.rect.x + 8.);
        let toc: Vec<_> = ed
            .page
            .art
            .iter()
            .filter_map(|a| {
                if let Picture::Inline(s) = &a.pic
                    && a.action
                        .as_deref()
                        .is_some_and(|id| id.starts_with("goto:"))
                {
                    return Some(s.text.as_ref());
                }
                None
            })
            .collect();
        assert_eq!(
            toc,
            [
                "01 山间笔记",
                "02 松林",
                "03 山顶",
                "04 回到湖边",
                "05 Wind and Water"
            ]
        );
        layout_parity(ed, w)
    });
    h.act("side:4");
    assert_eq!(
        h.apply(|ed, _, _| ed.doc.cursor()),
        sample.find("Wind").unwrap()
    );
    h.act("sidebar");
    h.act("goto:9");
    h.key("cmd-2");
    check(h, "0.1 山间笔记", "1.1 Wind and Water");
    h.key("cmd-z");
    check(h, "I. 山间笔记", "2.1 Wind and Water");
    assert_eq!(h.source(), sample);
    h.act("source");
    h.apply(|ed, _, _| assert_eq!(ed.page.rows[2].projection.text, "# 山间笔记"));
    h.act("source");
    h.key("cmd-a");
    h.key("cmd-c");
    assert_eq!(mac::call("paste", json!({}))["markdown"], sample);
    h.key("cmd-z");
    assert_eq!(h.source(), before);
    h.pass("heading_toc_outline_css_counter_reset_navigation_copy_source_and_undo");
    Ok(())
}

fn toc_levels(h: &mut Harness, themes: &std::path::Path) -> anyhow::Result<()> {
    use milktown::layout::Picture;
    let before = h.source();
    let title = "跨行标题 office e\u{301} 温度 🌈 👨‍👩‍👧‍👦 ".repeat(12);
    let sample = format!("Notes\n\n[TOC]\n\n# Start\n\n###### Hidden\n\n## {title}\n\n# End\n");
    fs::write(
        themes.join("Contents.css"),
        ".md-toc-content{counter-reset:linkrow}.md-toc-item::before{counter-increment:linkrow;content:counter(linkrow) '. '}.md-toc-h6{display:none}.md-toc-h2{margin-left:42px}.md-toc-h2 .md-toc-inner{font-size:18px;font-weight:bold;color:#296bbd}",
    )?;
    h.key("cmd-a");
    h.text(&sample);
    h.act("top-doc");
    h.act("theme:Contents");
    for _ in 0..100 {
        mac::call("pump", json!({"seconds":0.02}));
        h.apply(|ed, w, cx| ed.tick(w, cx));
        h.draw();
        if h.apply(|ed, _, _| !ed.theme.headers.is_empty()) {
            break;
        }
    }
    let target = sample.find("## 跨行").unwrap();
    let rect = h.apply(|ed, _, _| {
        let links: Vec<_> = ed
            .page
            .art
            .iter()
            .filter_map(|art| {
                if let Picture::Inline(line) = &art.pic
                    && let Some(to) = art.action.as_deref()?.strip_prefix("goto:")
                {
                    return Some((line, art.rect, to.parse::<usize>().unwrap()));
                }
                None
            })
            .collect();
        assert!(links.len() >= 4);
        assert_eq!(&*links[0].0.text, "1. Start");
        assert_eq!(&*links.last().unwrap().0.text, "3. End");
        let mut joined = String::new();
        for (line, r, id) in &links[1..links.len() - 1] {
            assert_eq!(*id, target);
            assert!(
                (r.x - links[0].1.x - 42.).abs() < 0.6,
                "{:?} {:?}",
                r,
                links[0].1
            );
            assert!(r.right() <= ed.page.width - ed.page.first_x + 1.0);
            assert_eq!(f32::from(line.font_size), 18.);
            assert!(!line.text.starts_with('\u{301}'));
            joined.push_str(&line.text);
        }
        assert_eq!(joined.trim(), format!("2. {}", title.trim()));
        links[2].1
    });
    h.click(rect.x + 3., rect.y + 41., false);
    assert_eq!(h.apply(|ed, _, _| ed.doc.line(ed.doc.cursor())), 8);
    assert_eq!(h.source(), sample);
    h.key("cmd-z");
    assert_eq!(h.source(), before);
    h.pass("toc_wrap_css_hidden_depth_counter_and_second_row_click");
    Ok(())
}

fn layout_parity(editor: &Editor, win: &Window) {
    use milktown::{
        document::Document,
        layout::{Modes, Page, Typesetter},
        media::Media,
    };
    let sample = "# A *heading*\r\n\r\n- [ ] Item\n- [x] 已选\n> quoted\n\n正文 **mixed** one\n\n```rs\nlet a = 70;\n```\n\n| a | b |\n|:--|--:|\n| x | 5 |\n\n[TOC]\n\n- n\n\n# 标题\n\n";
    let sample = format!("{sample}{}\n", include_str!("../fixtures/blocks.md"));
    let mut doc = Document::new(&sample.repeat(2));
    let mut page = Page::default();
    let mut media = Media::default();
    let mut seed = 45u64;
    let mut pick = |n: usize| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        (seed >> 32) as usize % n
    };
    let choices = [
        "text",
        "```\n",
        "\n\n",
        "---",
        "- [x] ",
        "__",
        "🌇",
        "-",
        "\r\n",
        "",
        "> ",
        "林木",
        "**后记**",
        " | ",
    ];
    let mut preferences = editor.prefs.clone();
    for i in 0..450 {
        preferences.set("preserve", if i / 49 % 2 == 0 { "true" } else { "false" });
        let p = doc.bound(pick(doc.len() + 1));
        match i % 19 {
            0 | 7 => doc.to(p, false),
            1 => doc.to(p, true),
            9 => doc.undo(false),
            _ => {
                let end = doc.bound((p + pick(8)).min(doc.len()));
                doc.replace(p..end, choices[pick(choices.len())])
            }
        }
        let mut engine = Typesetter {
            doc: &doc,
            mode: Modes {
                source: i / 60 % 2 == 1,
                focus: i / 43 % 2 == 1,
                zoom: if i / 100 == 1 { 1.15 } else { 1. },
                ..Default::default()
            },
            media: &mut media,
            path: None,
            prefs: &preferences,
            theme: &editor.theme,
            window: win,
        };
        let width = if i / 81 % 2 == 0 { 720. } else { 388. };
        page = engine.reflow(width, page);
        let full = engine.build(width);
        assert_eq!(page.positions, full.positions, "offsets at {i}");
        assert_eq!(page.rows.len(), full.rows.len(), "row count at {i}");
        assert_eq!(page.art.len(), full.art.len(), "decoration count at {i}");
        for (a, b) in page.rows.iter().zip(&full.rows) {
            assert_eq!(
                (a.logical, a.base, &a.projection.text, a.range()),
                (b.logical, b.base, &b.projection.text, b.range()),
                "line at {i}"
            );
            assert!(
                (a.rect.y - b.rect.y).abs() < 0.01,
                "edit {i}, {:?} != {:?}",
                a.rect,
                b.rect
            );
            assert_eq!(
                (a.rect.x, a.rect.w, a.rect.h),
                (b.rect.x, b.rect.w, b.rect.h)
            );
        }
        for (a, b) in page.art.iter().zip(&full.art) {
            assert_eq!(
                (&a.action, a.rect.x, a.rect.w),
                (&b.action, b.rect.x, b.rect.w),
                "decoration at {i}"
            );
            assert!((a.rect.y - b.rect.y).abs() < 0.01, "decoration at {i}");
        }
    }
}

fn external_tools(
    h: &mut Harness,
    dir: &std::path::Path,
    picture: &std::path::Path,
) -> anyhow::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let uploader = dir.join("upload tool.sh");
    let converter = dir.join("export tool.sh");
    fs::write(
        &uploader,
        "#!/bin/sh\nset -eu\n[ \"$1\" = '--target' ]\n[ \"$2\" = 'test only' ]\n[ -f \"$3\" ]\necho https://example.invalid/test.png\n",
    )?;
    fs::write(&converter, "#!/bin/sh\nset -eu\ncat > \"$1\"\n")?;
    for executable in [&converter, &uploader] {
        fs::set_permissions(executable, fs::Permissions::from_mode(0o700))?
    }
    h.apply(|ed, _, _| {
        ed.prefs.set("uploader", uploader.to_string_lossy());
        ed.prefs.set("uploaderArgs", "--target\\ntest only");
        ed.prefs.set("command", converter.to_string_lossy());
        ed.prefs.set("online", false);
    });
    h.key("cmd-a");
    h.apply(|ed, w, cx| ed.insert_file(picture, w, cx));
    h.draw();
    h.act("upload-one");
    assert!(
        h.source().contains("https://example.invalid/test.png"),
        "{}",
        h.source()
    );
    h.pass("local_uploader_arguments_without_network");
    h.key("cmd-a");
    h.text("---\ntypora-copy-images-to: upload\n---\n");
    h.apply(|ed, w, cx| ed.insert_file(picture, w, cx));
    h.draw();
    assert!(!h.source().contains("https://example.invalid"));
    h.key("enter");
    assert!(
        h.source().contains("https://example.invalid/test.png"),
        "{}",
        h.source()
    );
    h.pass("upload_directive_waits_for_explicit_consent");
    h.key("cmd-a");
    h.text("正文");
    h.act("image-document-upload");
    assert_eq!(
        h.source(),
        "---\r\ntypora-copy-images-to: upload\r\n---\r\n\r\n正文"
    );
    h.apply(|ed, w, cx| {
        ed.prefs.set("yamlUpload", true);
        ed.insert_file(picture, w, cx);
    });
    h.draw();
    assert!(h.source().contains("https://example.invalid/test.png"));
    h.act("image-global");
    assert!(!h.source().contains("typora-copy-images-to"));
    h.apply(|ed, _, _| ed.prefs.set("yamlUpload", false));
    h.pass("image_menu_document_upload_rule_obeys_preference");
    let note = dir.canonicalize()?.join("文章");
    let first = note.join("img1.png");
    let second = note.join("图 2.png");
    fs::copy(picture, &first)?;
    fs::copy(picture, &second)?;
    let input = "![A](img1.png)\n\n<img src=\"img1.png\" alt=\"other\">\n\n![B](图%202.png)\n";
    h.key("cmd-a");
    h.text(input);
    fs::write(
        &uploader,
        r#"#!/bin/sh
set -eu
[ "$#" = 5 ]
[ "$1" = "note name" ]
[ "$2" = "笔记" ]
cd "$(/usr/bin/dirname "$0")/文章"
[ "$3" = "$(pwd -P)/笔记.md" ]
[ "$4" = "$(pwd -P)/img1.png" ]
[ "$5" = "$(pwd -P)/图 2.png" ]
echo "status message"
echo "https://example.invalid/a(1).png?x=5&b=6"
echo "https://example.invalid/b.png"
"#,
    )?;
    h.apply(|ed, _, _| {
        ed.prefs.set(
            "uploader",
            format!("\"{}\" 'note name' ${{filename}}", uploader.display()),
        );
        ed.prefs.set("uploaderArgs", "${filepath}");
    });
    let selected = milktown::document::Selection {
        anchor: input.find("图%202.png").unwrap() + "图%202.png".len(),
        head: input.find("img1.png").unwrap(),
    };
    h.apply(|ed, _, _| ed.doc.select(selected));
    h.act("upload-all");
    let links = h.source();
    assert!(
        links.contains("![A](https://example.invalid/a%281%29.png?x=5&b=6)"),
        "{links}"
    );
    assert!(
        links.contains("<img src=\"https://example.invalid/a(1).png?x=5&amp;b=6\""),
        "{links}"
    );
    assert!(links.contains("![B](https://example.invalid/b.png)"));
    let translated = milktown::document::Selection {
        anchor: links.find("b.png)").unwrap() + "b.png".len(),
        head: selected.head,
    };
    assert_eq!(h.apply(|ed, _, _| ed.doc.sel), translated);
    h.key("cmd-z");
    assert_eq!(h.source(), input);
    assert_eq!(h.apply(|ed, _, _| ed.doc.sel), selected);
    h.key("cmd-shift-z");
    assert_eq!(h.source(), links);
    assert_eq!(h.apply(|ed, _, _| ed.doc.sel), translated);
    h.key("cmd-z");
    h.pass("upload_preserves_reverse_selection_across_markdown_and_html_then_undo_redo");
    fs::write(
        &uploader,
        "#!/bin/sh\necho https://example.invalid/single.png\n",
    )?;
    h.act("upload-all");
    assert_eq!(h.source(), input);
    fs::write(
        &uploader,
        "#!/bin/sh\necho https://example.invalid/ok.png\necho 'file:///wrong-type.png'\n",
    )?;
    h.act("upload-all");
    assert_eq!(h.source(), input);
    h.pass("bulk_image_upload_paths_templates_dedup_escape_all_or_nothing");
    fs::write(
        &uploader,
        r#"#!/bin/sh
set -eu
[ "$#" = 5 ]
echo https://example.invalid/one.png
echo https://example.invalid/two.png
"#,
    )?;
    h.key("cmd-a");
    h.key("backspace");
    h.apply(|ed, _, _| ed.prefs.set("images", "Upload"));
    h.cx.update_window(h.win.into(), |_, w, cx| {
        use gpui::{ExternalPaths, FileDropEvent};
        let position = point(px(510.), px(85.));
        for event in [
            FileDropEvent::Entered {
                position,
                paths: ExternalPaths([first.clone(), second.clone()].into_iter().collect()),
            },
            FileDropEvent::Pending { position },
            FileDropEvent::Submit { position },
        ] {
            w.dispatch_event(PlatformInput::FileDrop(event), cx);
        }
    })
    .unwrap();
    h.draw();
    let dropped = h.source();
    assert!(
        dropped.contains("https://example.invalid/one.png")
            && dropped.contains("https://example.invalid/two.png"),
        "{dropped}"
    );
    h.key("cmd-z");
    assert!(h.source().contains("图%202.png") && h.source().contains("img1.png"));
    h.key("cmd-z");
    assert_eq!(h.source(), "");
    h.pass("gpui_multi_image_drop_single_insert_transaction_then_single_upload");
    fs::write(
        &uploader,
        "#!/bin/sh\necho called > \"$0.unexpected\"\necho https://example.invalid/wrong.png\n",
    )?;
    let literal = "![before](img1.png) and `inside`";
    h.text(literal);
    h.act(&format!("goto:{}", literal.len() - 3));
    h.apply(|ed, w, cx| ed.insert_file(&second, w, cx));
    h.draw();
    assert!(!dir.join("upload tool.sh.unexpected").exists());
    assert!(h.source().starts_with("![before](img1.png)"));
    h.apply(|ed, _, _| ed.prefs.set("images", "Keep"));
    h.key("cmd-a");
    h.text(input);
    h.pass("inline_code_insert_does_not_upload_existing_adjacent_image");
    h.apply(|ed, _, _| {
        ed.prefs.set("uploader", uploader.to_string_lossy());
        ed.prefs.set("uploaderArgs", "");
    });
    fs::write(
        &uploader,
        r#"#!/bin/sh
set -eu
[ "$#" = 2 ]
[ -f "$1" ] && [ -f "$2" ]
printf '%s\n%s\n' "$1" "$2" > "$0.test"
echo https://example.invalid/apple.png
echo https://example.invalid/sea.png
"#,
    )?;
    let trace = dir.join("upload tool.sh.test");
    h.act("test_uploader");
    h.key("escape");
    assert!(!trace.exists());
    h.act("test_uploader");
    h.key("enter");
    let test_names = fs::read_to_string(&trace)?;
    assert_eq!(test_names.lines().count(), 2);
    assert!(test_names.contains("Apple.png") && test_names.contains("Sea Bird.png"));
    assert!(
        test_names
            .lines()
            .all(|p| !std::path::Path::new(p).exists())
    );
    h.key("enter");
    assert_eq!(h.source(), input);
    h.pass("test_uploader_confirmation_generated_files_cleanup_no_edit");
    for (service, args) in [
        ("PicGo-Core", "upload"),
        ("uPic", "-o url -u"),
        ("Picsee", "-u"),
        ("Upgit", ""),
    ] {
        fs::write(
            &uploader,
            format!(
                "#!/bin/sh\nset -eu\n[ \"$*\" = \"{}{}{}\" ]\necho 'https://example.invalid/single.png'\n",
                args,
                if args.is_empty() { "" } else { " " },
                first.display()
            ),
        )?;
        h.apply(|ed, _, _| ed.prefs.set("imageService", service));
        h.act("goto:2");
        h.act("upload-one");
        assert!(
            h.source()
                .starts_with("![A](https://example.invalid/single.png)"),
            "{service} {}",
            h.source()
        );
        h.key("cmd-z");
    }
    h.apply(|ed, _, _| ed.prefs.set("imageService", "Custom"));
    h.pass("local_picgo_core_upic_picsee_upgit_argument_adapters");
    for service in ["PicGo", "PicList"] {
        use std::io::{BufRead, BufReader, Read, Write};
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0))?;
        let port = listener.local_addr()?.port();
        let expected = json!({"list":[first,second]});
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(4)))
                .unwrap();
            let mut incoming = BufReader::new(&stream);
            let mut line = String::new();
            incoming.read_line(&mut line).unwrap();
            assert!(line.starts_with("POST /upload HTTP"));
            let mut length = 0;
            loop {
                line.clear();
                incoming.read_line(&mut line).unwrap();
                if line.trim().is_empty() {
                    break;
                }
                if let Some(n) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    length = n.trim().parse::<usize>().unwrap();
                }
            }
            assert!((1..8192).contains(&length));
            let mut data = vec![0; length];
            incoming.read_exact(&mut data).unwrap();
            assert_eq!(
                serde_json::from_slice::<serde_json::Value>(&data).unwrap(),
                expected
            );
            let body=json!({"success":true,"result":["https://example.invalid/one","https://example.invalid/two"]}).to_string();
            write!(stream,"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",body.len(),body).unwrap();
        });
        h.apply(|ed, _, _| {
            ed.prefs.set("imageService", service);
            ed.prefs.set("imagePort", port);
        });
        h.act("upload-all");
        assert!(
            h.source().contains("https://example.invalid/two"),
            "{service} {}",
            h.source()
        );
        assert_eq!(h.source().matches("https://example.invalid/one").count(), 2);
        server.join().unwrap();
        h.key("cmd-z");
        assert_eq!(h.source(), input);
    }
    h.apply(|ed, _, _| ed.prefs.set("imageService", "Custom"));
    h.pass("picgo_and_piclist_batch_loopback_adapter");
    let sample = "# 导出测试\n\n写作记录与 **Markdown**。\n\n- Apple\n- Garden\n\n```rust\nfn main() {}\n```\n";
    h.key("cmd-a");
    h.text(sample);
    let copy = dir.join("copy.output");
    h.apply(|ed, w, cx| ed.perform_export("custom", Some(copy.clone()), w, cx));
    h.draw();
    assert_eq!(fs::read_to_string(&copy)?, sample);
    h.pass("custom_export_stdin_and_path");
    let custom = h.apply(|ed, _, _| {
        let id =
            milktown::export::profiles::rename_or_add(&mut ed.prefs, None, "custom", "文稿转存")
                .unwrap();
        ed.prefs.set(
            &format!("export.{id}.commandArgs"),
            r#"--label 'typed with spaces' "${outputPath}" "${currentFileName}""#,
        );
        id
    });
    let quoted = dir.join("quoted ' (word) ; 色 ${currentFileName}.md");
    fs::write(
        &converter,
        "#!/bin/sh\nset -eu\n[ \"$#\" = 4 ]\n[ \"$1\" = '--label' ]\n[ \"$2\" = 'typed with spaces' ]\ncat > \"$3\"\n",
    )?;
    h.apply(|ed, w, cx| ed.perform_export(&custom, Some(quoted.clone()), w, cx));
    h.draw();
    assert_eq!(fs::read_to_string(&quoted)?, sample);
    h.key("cmd-a");
    h.text("无格式改动，第二版");
    h.act("export-again");
    assert_eq!(fs::read_to_string(&quoted)?, "无格式改动，第二版");
    h.apply(|ed, _, _| {
        milktown::export::profiles::modify(&mut ed.prefs, &custom, "remove").unwrap();
    });
    h.act("export-again");
    assert_eq!(fs::read_to_string(&quoted)?, "无格式改动，第二版");
    h.key("cmd-a");
    h.text(sample);
    h.pass("export_preset_reuse_and_quoted_arguments");
    fs::write(
        &converter,
        "#!/bin/sh\nset -eu\ncat > /dev/null\nif [ \"$#\" = 1 ]; then printf 'folder output' > \"$1/command-result\"; else printf 'no destination'; fi\n",
    )?;
    let custom = h.apply(|ed, _, _| {
        let id =
            milktown::export::profiles::rename_or_add(&mut ed.prefs, None, "custom", "外部处理")
                .unwrap();
        ed.prefs
            .set(&format!("export.{id}.customDestination"), "Folder");
        id
    });
    h.apply(|ed, w, cx| ed.perform_export(&custom, Some(dir.to_owned()), w, cx));
    h.draw();
    assert_eq!(
        fs::read_to_string(dir.join("command-result"))?,
        "folder output"
    );
    h.apply(|ed, _, _| {
        ed.prefs
            .set(&format!("export.{custom}.customDestination"), "None");
        ed.prefs.set(&format!("export.{custom}.showOutput"), true);
    });
    h.act(&format!("export-{custom}"));
    h.key("enter");
    assert_eq!(mac::call("paste", json!({}))["text"], "no destination");
    h.act("export-previous");
    h.key("escape");
    h.apply(|ed, _, _| {
        milktown::export::profiles::modify(&mut ed.prefs, &custom, "remove").unwrap();
    });
    h.pass("export_custom_folder_and_no_output_dialog");
    fs::write(
        &converter,
        "#!/bin/sh\ncat >/dev/null\nprintf 'partial' > \"$1\"\nexit 2\n",
    )?;
    h.apply(|ed, w, cx| ed.perform_export("custom", Some(copy.clone()), w, cx));
    h.draw();
    assert_eq!(fs::read_to_string(&copy)?, sample);
    assert!(!dir.read_dir()?.flatten().any(|f| {
        f.file_name()
            .to_string_lossy()
            .starts_with(".milktown-export-")
    }));
    h.pass("failed_external_export_preserves_previous_output");
    let Some(tool) = std::env::var_os("MILKTOWN_PANDOC") else {
        return Ok(());
    };
    pandoc_features(h, dir, &tool.to_string_lossy())?;
    h.apply(|ed, _, _| ed.prefs.set("pandoc", tool.to_string_lossy()));
    for kind in [
        "docx", "epub", "odt", "tex", "rtf", "rst", "markdown", "wiki", "textile", "opml",
    ] {
        let dest = dir.join(format!("milktown.{kind}"));
        h.apply(|ed, w, cx| ed.perform_export(kind, Some(dest.clone()), w, cx));
        h.draw();
        let bytes = fs::read(&dest).map_err(|err| anyhow::anyhow!("{kind}: {err}"))?;
        if matches!(kind, "docx" | "epub" | "odt") {
            assert_eq!(&bytes[..2], b"PK");
        } else if kind == "rtf" {
            assert!(bytes.starts_with(b"{\\rtf"));
            let decoded = std::process::Command::new("/usr/bin/textutil")
                .args(["-convert", "txt", "-stdout"])
                .arg(&dest)
                .output()?;
            assert!(decoded.status.success());
            assert!(String::from_utf8_lossy(&decoded.stdout).contains("导出测试"));
        } else {
            assert!(String::from_utf8_lossy(&bytes).contains("导出测试"))
        }
        h.pass(&format!("pandoc_export_{kind}"));
    }
    for (kind, ext, target, contains) in [
        ("pandoc", "json", "json", "pandoc-api-version"),
        ("reveal", "html", "revealjs", "class=\"reveal\""),
        ("markdown", "md", "gfm", "导出测试"),
    ] {
        let id = h.apply(|ed, _, _| {
            let id = milktown::export::profiles::rename_or_add(
                &mut ed.prefs,
                None,
                kind,
                &format!("Format {kind}"),
            )
            .unwrap();
            for (key, v) in [
                ("pandocTarget", target),
                ("markdownSpec", target),
                ("markdownEol", "crlf"),
                ("pandocExtra", "--metadata 'title=Test 4'"),
            ] {
                ed.prefs.set(&format!("export.{id}.{key}"), v)
            }
            id
        });
        let dest = dir.join(format!("profile-{kind}.{ext}"));
        h.apply(|ed, w, cx| ed.perform_export(&id, Some(dest.clone()), w, cx));
        h.draw();
        let output = fs::read_to_string(&dest).map_err(|err| anyhow::anyhow!("{kind}: {err}"))?;
        assert!(
            output.contains(contains),
            "wrong {kind} target or missing input"
        );
        if kind == "markdown" {
            assert!(output.contains("\r\n"));
        }
        h.pass(&format!("pandoc_profile_{kind}"));
    }
    let docx = dir.join("milktown.docx");
    h.apply(|ed, w, cx| ed.import_file(docx, w, cx));
    h.draw();
    let opened = h.cx.update(|cx| {
        cx.windows()
            .iter()
            .filter_map(|win| win.downcast::<Editor>())
            .filter_map(|win| win.read(cx).ok())
            .filter(|ed| ed.doc.source().contains("导出测试") && ed.file.path.is_none())
            .count()
    });
    assert_eq!(opened, 1);
    h.pass("pandoc_docx_reimport");
    Ok(())
}

fn document_move(
    h: &mut Harness,
    home: &std::path::Path,
    photo: &std::path::Path,
) -> anyhow::Result<()> {
    let root = home.canonicalize()?.join("文章");
    let archive = root.join("归档");
    let original = root.join("笔记.md");
    let new = archive.join("新 文.md");
    let old_images = root.join("笔记.assets");
    let images = archive.join("新 文.assets");
    fs::create_dir_all(&old_images)?;
    fs::create_dir(&archive)?;
    fs::copy(photo, old_images.join("月 色.jpg"))?;
    fs::write(root.join("说明.md"), "# Link")?;
    let body = "![view](./笔记.assets/月%20色.jpg \"caption\")\r\n\r\n[阅读](说明.md#标题)\r\n\r\n<img src=\"笔记.assets/月%20色.jpg\" />\r\n\r\n`![demo](笔记.assets/a)`  \r\n";
    fs::write(&original, body)?;
    h.apply(|ed, w, cx| {
        ed.prefs.set("imageFolder", "./${filename}.assets");
        ed.prefs.set("saveOnSwitch", true);
        ed.command(&format!("open:{}", original.display()), w, cx)
    });
    h.draw();
    assert_eq!(h.source(), body);
    h.apply(|ed, w, cx| ed.relocate(&original, &new, w, cx));
    h.act("escape");
    assert!(original.exists() && old_images.exists() && !new.exists());
    h.apply(|ed, w, cx| ed.relocate(&original, &new, w, cx));
    fs::write(&new, "占用")?;
    h.act("accept");
    assert!(original.exists() && old_images.exists() && !images.exists());
    assert_eq!(fs::read_to_string(&new)?, "占用");
    fs::remove_file(&new)?;
    h.apply(|ed, w, cx| ed.relocate(&original, &new, w, cx));
    h.act("accept");
    assert!(!original.exists() && !old_images.exists() && images.join("月 色.jpg").is_file());
    let modified = h.source();
    assert_eq!(
        modified.matches("新%20文.assets/月%20色.jpg").count(),
        2,
        "{modified}"
    );
    assert!(
        modified.contains("(../说明.md#标题)")
            && modified.contains("`![demo](笔记.assets/a)`  \r\n"),
        "{modified}"
    );
    h.act("save");
    assert_eq!(fs::read_to_string(&new)?, modified);
    h.pass("move_document_assets_rebase_and_collision_rollback");
    fs::write(&original, "后来的同名文件")?;
    h.act("side-undo");
    assert_eq!(fs::read_to_string(&original)?, "后来的同名文件");
    assert!(images.is_dir() && new.is_file());
    fs::remove_file(&original)?;
    h.act("side-undo");
    assert_eq!(h.source(), body);
    assert!(original.is_file() && !new.exists() && old_images.join("月 色.jpg").is_file());
    h.act("save");
    assert_eq!(fs::read_to_string(&original)?, body);
    h.pass("undo_move_refuses_collision_and_restores_link_spellings");
    let recycle = root.join("Trash.localized");
    fs::create_dir(&recycle)?;
    let retired = recycle.join("笔记 2.md");
    fs::rename(&original, &retired)?;
    h.apply(|ed, w, cx| ed.did_trash(&original, Some(&retired), w, cx));
    h.draw();
    assert!(h.apply(|ed, _, _| ed.file.path.is_none() && ed.doc.dirty()));
    h.key("cmd-down");
    h.text("编辑仍保留");
    let text = h.source();
    h.act("side-undo");
    assert!(h.apply(|ed, _, _| ed.file.path.as_ref() == Some(&original)
        && ed.doc.dirty()
        && !ed.file.external()));
    assert_eq!(h.source(), text);
    assert_eq!(fs::read_to_string(&original)?, body);
    h.act("save");
    assert_eq!(fs::read_to_string(&original)?, text);
    h.pass("undo_simulated_trash_reattaches_live_document");
    Ok(())
}

fn tree_interaction(h: &mut Harness, home: &std::path::Path) -> anyhow::Result<()> {
    let root = home.join("files");
    let sub = root.join("Drafts");
    fs::create_dir_all(&sub)?;
    let first = root.join("note 2.md");
    let second = root.join("note 10.md");
    fs::write(&first, "SECOND")?;
    fs::write(&second, "TENTH")?;
    let external = home.join("External.md");
    fs::write(&external, "EXTERNAL")?;
    h.act("set:sort:Natural");
    h.act("set:groupFolders:true");
    h.act("set:reverse:false");
    h.act(&format!("open:{}", root.display()));
    h.draw();
    let drag = |h: &mut Harness, from: (f32, f32), to: (f32, f32), copy: bool| {
        let a = point(px(from.0), px(from.1));
        let b = point(px(to.0), px(to.1));
        let modifiers = gpui::Modifiers {
            alt: copy,
            ..Default::default()
        };
        h.cx.update_window(h.win.into(), |_, w, cx| {
            w.simulate_mouse_move(a, cx);
        })
        .unwrap();
        h.draw();
        h.cx.update_window(h.win.into(), |_, w, cx| {
            w.dispatch_event(
                PlatformInput::MouseDown(MouseDownEvent {
                    button: MouseButton::Left,
                    position: a,
                    modifiers,
                    click_count: 1,
                    first_mouse: false,
                }),
                cx,
            );
        })
        .unwrap();
        h.draw();
        h.cx.update_window(h.win.into(), |_, w, cx| {
            w.dispatch_event(
                PlatformInput::MouseMove(gpui::MouseMoveEvent {
                    position: b,
                    pressed_button: Some(MouseButton::Left),
                    modifiers,
                }),
                cx,
            );
            assert!(cx.has_active_drag(), "GPUI did not pick up sidebar row");
        })
        .unwrap();
        h.draw();
        h.cx.update_window(h.win.into(), |_, w, cx| {
            w.dispatch_event(
                PlatformInput::MouseUp(MouseUpEvent {
                    button: MouseButton::Left,
                    position: b,
                    modifiers,
                    click_count: 1,
                }),
                cx,
            );
            assert!(!cx.has_active_drag());
        })
        .unwrap();
        h.draw();
    };
    let row = |i: u8| (83., 105. + 30. * f32::from(i));
    // A pointer enters the bar before the controls fade in.
    let hover = |h: &mut Harness, x: f32, y: f32| {
        h.cx.update_window(h.win.into(), |_, w, cx| {
            w.simulate_mouse_move(point(px(x), px(y)), cx)
        })
        .unwrap();
        h.draw();
    };
    milktown::storage::clear_recent(true)?;
    let temp_path = sub.canonicalize()?;
    milktown::storage::remember(&temp_path, true);
    let sidebar = h.apply(|ed, _, _| ed.prefs.number("sideWidth"));
    let width = if sidebar == 0 { 270. } else { sidebar as f32 };
    hover(h, 100., 684.);
    h.click(100., 684., false);
    let top = 700. - 2. - 231.;
    let by_name = width - 4. - 11. - 3. * 25. + 11.;
    h.click(by_name, top + 166., false);
    assert_eq!(h.apply(|ed, _, _| ed.prefs.get("sort").to_string()), "Name");
    h.click(by_name, top + 166., false);
    assert!(h.apply(|ed, _, _| ed.prefs.on("reverse")));
    h.click(by_name - 25., top + 166., false);
    assert_eq!(
        h.apply(|ed, _, _| ed.prefs.get("sort").to_string()),
        "Natural"
    );
    assert!(!h.apply(|ed, _, _| ed.prefs.on("reverse")));
    hover(h, 72., top + 218.);
    h.click(width - 36., top + 218., false);
    assert!(milktown::storage::pinned().contains(&temp_path));
    hover(h, 72., top + 218.);
    h.click(width - 19., top + 218., false);
    assert!(!milktown::storage::recent_and_pinned().contains(&temp_path) && temp_path.exists());
    h.key("escape");
    h.pass("folder_action_sort_direction_pin_and_remove_without_deleting");
    drag(h, row(1), row(0), false);
    let dest = sub.join("note 2.md");
    assert!(
        dest.exists() && !first.exists() && second.exists(),
        "expected numeric sort and a move into Drafts"
    );
    h.act("side-undo");
    assert!(first.exists() && !dest.exists());
    h.pass("gpui_tree_drag_reorder_folder_move_and_undo");
    h.act("side-collapse");
    h.draw();
    let before = h.source();
    drag(h, row(2), (433., 88.), false);
    assert!(
        h.source().contains("[note 10.md]("),
        "body drop {}",
        h.source().chars().take(160).collect::<String>()
    );
    assert!(second.exists());
    h.key("cmd-z");
    assert_eq!(h.source(), before);
    h.pass("drag_tree_document_into_body_creates_link");
    drag(h, row(1), row(0), true);
    assert!(
        dest.exists() && first.exists(),
        "Option-drag should copy rather than move"
    );
    h.act("side-collapse");
    h.draw();
    h.click(row(2).0, row(2).1, false);
    if h.source() != "TENTH" {
        h.act("secondary");
    }
    assert_eq!(h.source(), "TENTH");
    h.pass("option_drag_makes_copy_and_click_still_opens");
    h.key("cmd-a");
    h.key("cmd-ctrl-3");
    for key in [
        "cmd-up",
        "backspace",
        "delete",
        "cmd-b",
        "shift-down",
        "cmd-x",
    ] {
        h.key(key);
    }
    assert_eq!(h.source(), "TENTH");
    assert_eq!(h.selected(), "TENTH");
    h.key("right");
    h.key("right");
    h.key("enter");
    assert_eq!(
        h.apply(|ed, _, _| ed.file.path.clone()),
        Some(dest.canonicalize()?)
    );
    h.key("cmd-ctrl-3");
    h.key("left");
    h.key("left");
    h.key("down");
    h.key("enter");
    assert_eq!(
        h.apply(|ed, _, _| ed.file.path.clone()),
        Some(first.canonicalize()?)
    );
    h.click(row(0).0, row(0).1, false);
    h.key("right");
    h.key("enter");
    assert_eq!(
        h.apply(|ed, _, _| ed.file.path.clone()),
        Some(dest.canonicalize()?)
    );
    h.pass("tree_keys_select_child_parent_and_folder_click_without_editing_document");
    h.key("cmd-ctrl-2");
    h.text("note 10");
    assert_eq!(h.source(), "SECOND");
    h.key("enter");
    assert_eq!(h.source(), "TENTH");
    h.key("cmd-ctrl-3");
    h.key("pageup");
    h.key("pagedown");
    h.key("enter");
    assert_eq!(h.source(), "TENTH");
    h.key("cmd-ctrl-3");
    h.key("home");
    h.key("escape");
    h.key("cmd-a");
    h.text("draft");
    assert_eq!(h.source(), "draft");
    h.key("cmd-z");
    h.act("side-collapse");
    assert_eq!(h.source(), "TENTH");
    h.pass("article_filter_tree_paging_escape_returns_focus_to_body");
    let inbound = |h: &mut Harness| {
        use gpui::{ExternalPaths, FileDropEvent};
        let position = point(px(76.), px(105.));
        h.cx.update_window(h.win.into(), |_, w, cx| {
            for event in [
                FileDropEvent::Entered {
                    position,
                    paths: ExternalPaths([external.clone()].into_iter().collect()),
                },
                FileDropEvent::Pending { position },
                FileDropEvent::Submit { position },
            ] {
                w.dispatch_event(PlatformInput::FileDrop(event), cx);
            }
        })
        .unwrap();
        h.draw();
    };
    inbound(h);
    assert_eq!(fs::read_to_string(sub.join("External.md"))?, "EXTERNAL");
    fs::write(&external, "CHANGED")?;
    inbound(h);
    assert_eq!(fs::read_to_string(sub.join("External.md"))?, "EXTERNAL");
    assert_eq!(fs::read_to_string(&external)?, "CHANGED");
    h.pass("finder_drop_copies_without_overwriting");
    h.act("side-collapse");
    h.key("cmd-a");
    let original = h.source();
    let selection = h.selected();
    h.key("cmd-ctrl-3");
    h.key("cmd-down");
    h.key("cmd-c");
    let copied = mac::call("paste-file-list", json!({}));
    assert_eq!(copied, json!([second.canonicalize()?]));
    assert_eq!(mac::call("has-file-list", json!({})), true);
    h.act("side-copy");
    assert_eq!(
        mac::call("paste", json!({}))["text"],
        json!(second.canonicalize()?)
    );
    h.key("cmd-c");
    h.key("cmd-up");
    h.key("cmd-v");
    let tenth = sub.join("note 10.md");
    assert_eq!(fs::read_to_string(&tenth)?, "TENTH");
    fs::write(&tenth, "keep this revision")?;
    h.key("cmd-v");
    assert_eq!(fs::read_to_string(&tenth)?, "keep this revision");
    assert_eq!(h.source(), original);
    assert_eq!(h.selected(), selection);
    h.pass("file_tree_clipboard_copies_finder_urls_not_text_and_preserves_conflicts");
    h.key("cmd-up");
    h.key("cmd-c");
    h.key("cmd-v");
    assert!(!sub.join("Drafts").exists());
    let alpha = home.join("甲.md");
    let beta = home.join("乙 文件.md");
    fs::write(&alpha, "甲")?;
    fs::write(&beta, "乙")?;
    assert_eq!(
        mac::call("copy-file-list", json!({"paths":[alpha,beta]})),
        true
    );
    h.key("cmd-v");
    assert_eq!(fs::read_to_string(sub.join("甲.md"))?, "甲");
    assert_eq!(fs::read_to_string(sub.join("乙 文件.md"))?, "乙");
    assert_eq!(h.source(), original);
    h.pass("tree_paste_multiple_selected_urls_and_block_recursive_folder_paste");
    fs::remove_file(&tenth)?;
    h.act("side-collapse");
    h.key("cmd-down");
    h.key("cmd-c");
    h.act("side-move-menu");
    h.key("enter");
    assert_eq!(fs::read_to_string(&tenth)?, "TENTH");
    assert!(!second.exists());
    h.key("cmd-z");
    assert_eq!(fs::read_to_string(&second)?, "TENTH");
    assert!(!tenth.exists());
    h.key("cmd-down");
    h.key("cmd-c");
    h.act("side-copy-menu");
    h.key("enter");
    assert_eq!(fs::read_to_string(&tenth)?, "TENTH");
    assert_eq!(fs::read_to_string(&second)?, "TENTH");
    h.key("escape");
    h.pass("file_tree_target_menus_move_undo_copy_active_file");
    let document = h.apply(|ed, _, _| ed.file.path.clone());
    h.act(&format!("open:{}", sub.display()));
    h.act("title-options");
    h.key("escape");
    h.act("reveal-sidebar");
    assert_eq!(
        h.apply(|ed, _, _| ed.file.folder.clone()),
        document
            .as_deref()
            .and_then(std::path::Path::parent)
            .map(std::path::Path::to_path_buf)
    );
    assert_eq!(h.apply(|ed, _, _| ed.file.path.clone()), document);
    assert_eq!(h.source(), "TENTH");
    h.pass("title_reveal_sidebar_returns_to_document_tree_from_unrelated_folder");
    h.act(&format!("pin:{}", sub.display()));
    h.key("escape");
    h.key("cmd-shift-o");
    h.text("Drafts");
    h.key("enter");
    assert_eq!(
        h.apply(|ed, _, _| ed.file.folder.clone()),
        Some(sub.canonicalize()?)
    );
    h.act("clear_recent");
    h.act("accept");
    assert!(milktown::storage::pinned().contains(&sub));
    h.act(&format!("unpin:{}", sub.display()));
    h.key("escape");
    assert!(milktown::storage::pinned().is_empty());
    h.pass("pin_quick_open_directory_and_unpin");
    h.key("cmd-a");
    h.text("new edits");
    let renamed = root.join("Finder renamed.md");
    fs::rename(&second, &renamed)?;
    h.key("cmd-s");
    assert_eq!(fs::read_to_string(&renamed)?, "new edits");
    assert!(!second.exists());
    assert_eq!(
        h.apply(|ed, _, _| ed.file.path.clone()),
        Some(renamed.canonicalize()?)
    );
    h.key("cmd-a");
    h.text("unsaved");
    fs::rename(&renamed, &second)?;
    fs::write(&second, "updated elsewhere")?;
    h.key("cmd-s");
    assert_eq!(fs::read_to_string(&second)?, "updated elsewhere");
    assert_eq!(h.source(), "unsaved");
    assert!(h.apply(|ed, _, _| ed.file.conflict));
    h.key("escape");
    h.pass("manual_save_follows_moved_document_and_refuses_external_change");
    Ok(())
}

// Real URLSession and GPUI jobs, using only an ephemeral loopback listener.
// The anonymous test pasteboard is kept separate from the user's clipboard.
fn remote_images(
    h: &mut Harness,
    home: &std::path::Path,
    sample: &std::path::Path,
) -> anyhow::Result<()> {
    use std::{
        io::{Read, Write},
        net::TcpListener,
        sync::atomic::{AtomicBool, AtomicUsize, Ordering},
        thread,
    };
    let listener = TcpListener::bind(("127.0.0.1", 0))?;
    listener.set_nonblocking(true)?;
    let base = format!("http://{}", listener.local_addr()?);
    let image = fs::read(sample)?;
    let running = Arc::new(AtomicBool::new(true));
    let requests = Arc::new(AtomicUsize::new(0));
    let server_requests = requests.clone();
    let (release, delayed) = std::sync::mpsc::channel();
    let server_running = running.clone();
    let server = thread::spawn(move || {
        while server_running.load(Ordering::Relaxed) {
            let Ok((mut stream, _)) = listener.accept() else {
                thread::sleep(Duration::from_millis(2));
                continue;
            };
            stream.set_nonblocking(false).unwrap();
            let _ = stream.set_read_timeout(Some(Duration::from_millis(1000)));
            let mut buf = [0; 4096];
            let Ok(n) = stream.read(&mut buf) else {
                continue;
            };
            let request = String::from_utf8_lossy(&buf[..n]);
            let name = request.split_whitespace().nth(1).unwrap_or_default();
            server_requests.fetch_add(1, Ordering::Relaxed);
            if name == "/test.vtt" {
                let bytes = include_bytes!("../fixtures/subtitles/en.vtt");
                let _ = write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Type: text/vtt\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    bytes.len()
                );
                let _ = stream.write_all(bytes);
            } else if name == "/huge" {
                let _=stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nContent-Length: 80000000\r\nConnection: close\r\n\r\n");
                let _ = stream.write_all(&image);
                let _ = stream.write_all(&[0; 16384]);
                // Keep the connection open until the client rejects the length.
                let _ = stream.read(&mut buf);
            } else if name == "/missing" {
                let _ = stream.write_all(
                    b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                );
            } else if name == "/redirect" {
                let _=stream.write_all(b"HTTP/1.1 302 Found\r\nLocation: /valid.png\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
            } else if name == "/short" {
                let _ = stream.write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Length: 1000\r\nConnection: close\r\n\r\nsome",
                );
            } else {
                if name == "/pending.png" && delayed.recv_timeout(Duration::from_secs(8)).is_err() {
                    continue;
                }
                if name == "/slow" {
                    thread::sleep(Duration::from_millis(80));
                }
                let _ = write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    image.len()
                );
                let _ = stream.write_all(&image);
            }
        }
    });
    plain_compare::remote_images(h, home, &base, &requests, &release)?;
    let wait = |id| {
        for _ in 0..220 {
            mac::call("pump", json!({"seconds":0.010}));
            if let Some(value) = mac::take(id) {
                return value;
            }
        }
        panic!("No response for {id}");
    };
    {
        use milktown::player::{Captions, Clip};
        let clip=Clip::parse(&format!(r#"<video src="sample.mp4"><track src="{base}/test.vtt"><track src="{base}/huge"></video>"#),0).unwrap();
        let mut captions = Captions::default();
        captions.select(&clip.tracks, Some(0), None, None, false, 0.);
        assert!(captions.failed && !captions.loading());
        for index in [0, 1] {
            captions.select(&clip.tracks, Some(index), None, None, true, 0.);
            assert!(captions.loading());
            for _ in 0..200 {
                mac::call("pump", json!({"seconds":0.01}));
                captions.update(2.2);
                if !captions.loading() {
                    break;
                }
            }
            assert!(!captions.loading());
            if index == 0 {
                assert_eq!(
                    captions.text(),
                    "Drag the playhead to revisit the first line."
                );
            } else {
                assert!(captions.failed && captions.text().is_empty());
            }
        }
        captions.select(&clip.tracks, Some(0), None, None, true, 0.);
        captions.select(&clip.tracks, None, None, None, true, 0.);
        mac::call("pump", json!({"seconds":0.05}));
        captions.update(0.);
        assert!(!captions.loading() && captions.text().is_empty() && !captions.failed);
        h.pass("caption_fetch_loopback_disabled_oversized_and_cancelled");
    }
    for (name, reason) in [
        ("huge", "Image too large"),
        ("missing", "404"),
        ("short", ""),
    ] {
        let response = wait(mac::start(
            None,
            "image",
            json!({"url":format!("{base}/{name}")}),
        ));
        assert!(
            response["error"]
                .as_str()
                .is_some_and(|s| s.contains(reason)),
            "{name} {response}"
        );
    }
    let id = mac::start(None, "image", json!({"url":format!("{base}/redirect")}));
    let value = wait(id);
    assert!(value["width"].as_f64().unwrap_or(0.) > 0., "{value}");
    assert!(mac::bitmap(id, "", 0, 0).is_some());
    let id = mac::start(
        None,
        "image",
        json!({"url":format!("{base}/valid.png"),"store":true}),
    );
    assert_eq!(wait(id)["ext"], "png");
    let occupied = home.join("occupied.png");
    fs::write(&occupied, b"keep")?;
    assert!(mac::call("store-image", json!({"id":id,"path":occupied})).is_string());
    assert_eq!(fs::read(&occupied)?, b"keep");
    h.pass("urlsession_rejects_oversize_truncated_and_missing_without_overwrite");
    let doc = format!(
        "![a]({base}/sky%20blue.js?x=y)\n\n<img alt=\"b\" src=\"{base}/sky%20blue.js?x=y\">\n\n![c]({base}/missing)\n"
    );
    h.key("cmd-a");
    h.text(&doc);
    let dir = home.join("Downloaded");
    fs::create_dir(&dir)?;
    fs::write(dir.join("sky blue.png"), b"keep")?;
    h.apply(|ed, w, cx| ed.transfer_images("move-images-all", &dir, w, cx));
    assert_eq!(h.source(), doc);
    h.apply(|ed, w, cx| {
        ed.prefs.set("online", true);
        ed.transfer_images("image-all", &dir, w, cx);
    });
    let tick = |h: &mut Harness| {
        mac::call("pump", json!({"seconds":0.013}));
        h.apply(|ed, w, cx| ed.tick(w, cx));
        h.draw();
    };
    for _ in 0..100 {
        tick(h);
        if h.source() != doc {
            break;
        }
    }
    let after = h.source();
    assert_eq!(
        after.matches("Downloaded/sky%20blue-1.png").count(),
        2,
        "{after}"
    );
    assert!(after.contains(&format!("{base}/missing")));
    assert_eq!(fs::read(dir.join("sky blue-1.png"))?, fs::read(sample)?);
    assert_eq!(fs::read_dir(&dir)?.count(), 2);
    h.key("cmd-z");
    assert_eq!(h.source(), doc);
    h.pass("remote_copy_all_deduplicates_keeps_existing_handles_partial_failure_undo");
    h.act("goto:3");
    mac::clipboard("before", None);
    h.act("copy-file-image");
    for _ in 0..100 {
        tick(h);
        if mac::call("paste", json!({}))["image"] == true {
            break;
        }
    }
    assert_eq!(mac::call("paste", json!({}))["image"], true);
    h.key("cmd-a");
    h.text(&format!("![next]({base}/slow)"));
    h.act("goto:4");
    h.act("copy-file-image");
    mac::clipboard("after", None);
    h.apply(|ed, w, cx| ed.transfer_images("image-copy", &dir, w, cx));
    h.key("cmd-a");
    h.text("新的内容");
    for _ in 0..21 {
        tick(h);
    }
    assert_eq!(mac::call("paste", json!({}))["text"], "after");
    assert_eq!(fs::read_dir(&dir)?.count(), 2);
    assert_eq!(h.source(), "新的内容");
    h.pass("remote_clipboard_and_document_updates_only_while_current");
    let asset_dir = home.join("PastedImages");
    let original = home.join("Skipped.png");
    fs::copy(sample, &original)?;
    let display = |h: &mut Harness| h.apply(|ed, _, _| ed.prefs.get("imageFolder").to_owned());
    let initial = display(h);
    h.apply(|ed, _, _| {
        ed.prefs.set("imageFolder", asset_dir.to_string_lossy());
        ed.prefs.set("images", "Copy");
        ed.prefs.set("applyLocal", false);
        ed.prefs.set("applyRemote", false);
    });
    h.key("cmd-a");
    h.apply(|ed, w, cx| ed.insert_file(&original, w, cx));
    assert!(!asset_dir.exists());
    assert!(!h.source().contains("PastedImages"));
    h.key("cmd-a");
    let remote = format!("![A]({base}/new.png)\n\n![B]({base}/new.png)");
    mac::clipboard(&remote, None);
    h.act("paste");
    for _ in 0..8 {
        tick(h);
    }
    assert_eq!(h.source(), remote);
    assert!(!asset_dir.exists());
    h.act("set:applyRemote:true");
    h.key("cmd-a");
    h.act("paste");
    for _ in 0..70 {
        tick(h);
        if h.source().contains("PastedImages") {
            break;
        }
    }
    assert_eq!(
        h.source().matches("PastedImages/new.png").count(),
        2,
        "{}",
        h.source()
    );
    assert_eq!(fs::read_dir(&asset_dir)?.count(), 1);
    h.key("cmd-z");
    assert_eq!(h.source(), remote);
    h.key("cmd-a");
    let next = format!("{base}/command.png");
    mac::clipboard(&next, None);
    h.text("inline");
    h.key("cmd-a");
    h.act("image");
    for _ in 0..70 {
        tick(h);
        if h.source().contains("command.png") && !h.source().contains("http://") {
            break;
        }
    }
    assert!(
        h.source().contains("PastedImages/command.png"),
        "{}",
        h.source()
    );
    h.pass("remote_insert_rule_independent_from_local_paste_and_menu");
    h.key("cmd-a");
    let old = format!("![existing]({base}/previous.png)\n\n");
    h.text(&old);
    let html = format!("<div><img src=\"{base}/fromhtml.png\" alt=\"Test\"></div>");
    mac::call("copy", json!({"text":"Test","html":html,"markdown":null}));
    h.act("paste");
    for _ in 0..110 {
        tick(h);
        if h.source().contains("PastedImages/fromhtml.png") {
            break;
        }
    }
    assert!(h.source().starts_with(&old));
    assert!(
        h.source().contains("PastedImages/fromhtml.png"),
        "{}",
        h.source()
    );
    assert!(!asset_dir.join("previous.png").exists());
    h.pass("rich_paste_only_copies_images_introduced_by_the_insert");
    h.key("cmd-a");
    let captured = asset_dir.join("received");
    let uploader = asset_dir.join("service.sh");
    fs::write(
        &uploader,
        format!(
            "#!/bin/sh\nset -eu\n[ $# = 1 ]\n[ -f \"$1\" ]\nprintf '%s' \"$1\" > '{}'\necho 'https://example.invalid/new.png'\n",
            captured.display()
        ),
    )?;
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(&uploader, fs::Permissions::from_mode(0o700))?;
    h.apply(|ed, _, _| {
        ed.prefs.set("uploader", uploader.to_string_lossy());
        ed.prefs.set("images", "Upload");
    });
    let mix = format!("![private]({})\n\n{remote}", original.display());
    mac::clipboard(&mix, None);
    h.act("paste");
    for _ in 0..120 {
        tick(h);
        if h.source().contains("example.invalid") {
            break;
        }
    }
    assert_eq!(
        h.source()
            .matches("https://example.invalid/new.png")
            .count(),
        2,
        "{}",
        h.source()
    );
    assert!(
        h.source()
            .contains(&format!("![private]({})", original.display()))
    );
    let staged = PathBuf::from(fs::read_to_string(&captured)?);
    assert!(staged.starts_with(std::env::temp_dir()) && !staged.exists());
    assert!(original.exists());
    h.pass("remote_reupload_deduplicates_excludes_local_paths_and_removes_temporary_files");
    h.apply(|ed, _, _| {
        ed.prefs.set("imageFolder", &initial);
        ed.prefs.set("images", "Keep");
        ed.prefs.set("applyLocal", true);
        ed.prefs.set("applyRemote", false);
        ed.prefs.set("uploader", "");
    });
    h.apply(|ed, _, _| ed.prefs.set("online", false));
    running.store(false, Ordering::Relaxed);
    server.join().unwrap();
    Ok(())
}

fn inspect_theme(h: &mut Harness) {
    let before = h.source();
    h.key("cmd-a");
    let source = "# 晨风🪁\n\n原文内容\n\n- [X] 已看";
    h.text(source);
    h.act("goto:5");
    let revision = h.apply(|ed, _, _| ed.doc.revision);
    let font =
        |h: &mut Harness| h.apply(|ed, _, _| f32::from(ed.page.row_at(5).unwrap().line.font_size));
    let size = font(h);
    let copied = || {
        mac::call("paste", json!({}))["text"]
            .as_str()
            .unwrap_or_default()
            .to_owned()
    };
    h.key("cmd-alt-i");
    h.act("inspect-copy");
    let info = copied();
    assert!(
        info.contains("GPUI") && info.contains("UTF-16 +3"),
        "{info}"
    );
    h.act("inspect-rule");
    h.text("#write h1 {font-size: 46px; color: #238bc9;}");
    h.key("enter");
    for _ in 0..100 {
        mac::call("pump", json!({"seconds":0.025}));
        h.apply(|ed, w, cx| ed.tick(w, cx));
        h.draw();
        if font(h) == 46. {
            break;
        }
    }
    assert_eq!(font(h), 46.);
    h.act("inspect-copy");
    let css = copied();
    assert!(
        css.contains("#write h1")
            && css.contains("color: #238bc9;")
            && css.contains("font-size: 46px;"),
        "{css}"
    );
    h.act("inspect-selector:#write");
    h.act("inspect-copy");
    assert!(copied().starts_with("#write {"));
    h.act("inspect-auto");
    h.act("bottom-doc");
    h.act("inspect-copy");
    assert!(copied().contains(".task-list-done"), "{}", copied());
    h.act("inspect-rule");
    h.text("#write h1 {background:url(https://example.org);}");
    h.key("enter");
    assert_eq!(font(h), 46.);
    h.key("escape");
    assert_eq!(font(h), size);
    assert_eq!(h.source(), source);
    assert_eq!(revision, h.apply(|ed, _, _| ed.doc.revision));
    h.act("inspect-element");
    h.act("inspect-rule");
    h.text("h1 {font-size: 55px;}");
    h.key("enter");
    h.apply(|ed, w, cx| ed.tick(w, cx));
    h.act("theme:Night");
    h.act("theme:GitHub");
    h.act("devtools");
    assert_eq!(font(h), size);
    h.key("cmd-z");
    assert_eq!(h.source(), before);
    h.pass("native_inspector_css_preview_resets_and_undo_preserves_document");
}

fn version_comparison(h: &mut Harness, home: &std::path::Path) -> anyhow::Result<()> {
    let file = home.join("历史.md");
    let current = "# 日志\n\n今天正在下雨。";
    for source in [
        "# 日志\r\n\r\n昨天很冷。\r\n\r\n**记得穿外套**",
        "# 日志\n\n早上有微风。",
    ] {
        fs::write(&file, source)?;
        assert_eq!(mac::call("version", json!({"path":file})), true);
    }
    fs::write(&file, current)?;
    let stored = mac::call("versions", json!({"path":file}));
    let prior = stored
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| fs::read_to_string(entry["path"].as_str().unwrap()).unwrap())
        .collect::<Vec<_>>();
    assert!(prior.len() >= 2);
    h.act(&format!("open:{}", file.display()));
    assert_eq!(h.source(), current);
    h.act("bottom-doc");
    h.text("尚未保存。");
    let draft = h.source();
    h.act("history");
    h.key("right");
    h.key("cmd-/");
    h.key("escape");
    assert_eq!(h.source(), draft);
    h.act("history");
    h.act("history-dates");
    h.key("down");
    h.key("enter");
    h.key("enter");
    assert_eq!(h.source(), prior[1]);
    assert_eq!(
        h.apply(|ed, _, _| ed.doc.eol),
        if prior[1].contains("\r\n") {
            "\r\n"
        } else {
            "\n"
        }
    );
    assert_eq!(fs::read_to_string(&file)?, current);
    h.key("cmd-z");
    assert_eq!(h.source(), draft);
    assert_eq!(h.apply(|ed, _, _| ed.doc.eol), "\n");
    h.act("readonly");
    h.act("history");
    h.key("enter");
    h.key("escape");
    assert_eq!(h.source(), draft);
    h.act("readonly");
    h.act("history");
    h.apply(|ed, _, _| ed.doc.insert("!"));
    let changed = h.source();
    h.key("enter");
    assert_eq!(h.source(), changed);
    h.key("cmd-s");
    assert_eq!(fs::read_to_string(&file)?, changed);
    h.pass("nsfileversion_compare_preview_cancel_restore_eol_undo_and_stale_guard");
    let entries = || mac::call("versions", json!({"path":file}));
    let present = entries();
    let first = &present[0];
    assert_eq!(
        mac::call(
            "remove-version",
            json!({"path":file,"versionPath":file,"token":first["token"]})
        ),
        false
    );
    assert_eq!(
        mac::call(
            "remove-version",
            json!({"path":file,"versionPath":first["path"],"token":null})
        ),
        false
    );
    h.act("history");
    h.act("history-delete");
    h.key("escape");
    h.act("history-confirm-delete");
    assert_eq!(entries(), present);
    h.act("history-delete");
    h.key("enter");
    assert_eq!(entries(), present);
    h.act("history-delete");
    h.act("history-confirm-delete");
    let left = entries();
    assert_eq!(
        present.as_array().unwrap()[1..],
        left.as_array().unwrap()[..]
    );
    assert_eq!(h.source(), changed);
    assert_eq!(fs::read_to_string(&file)?, changed);
    h.key("escape");
    h.pass("version_delete_only_selected_historical_entry_after_confirmation");
    Ok(())
}

fn failed_opens(h: &mut Harness, home: &std::path::Path) -> anyhow::Result<()> {
    let miss = home.join("原先不存在的文稿.md");
    let open = format!("open:{}", miss.display());
    let original = h.source();
    h.act("bottom-doc");
    h.text("草稿");
    let draft = h.source();
    h.act(&open);
    h.text("blocked");
    assert_eq!(h.source(), draft);
    h.key("escape");
    h.key("cmd-z");
    assert_eq!(h.source(), original);
    h.act(&open);
    fs::write(&miss, "new")?;
    h.key("enter");
    assert_eq!(h.source(), "new");
    h.pass("open_missing_file_preserves_dirty_document_then_retries");
    h.act("bottom-doc");
    fs::write(&miss, [0, 0, 255, 0])?;
    h.act("reload");
    h.text("blocked");
    assert_eq!(h.source(), "new");
    fs::write(&miss, "new 🎁")?;
    h.key("enter");
    assert_eq!(h.source(), "new 🎁");
    assert_eq!(h.apply(|ed, _, _| ed.doc.cursor()), 3);
    assert!(!h.apply(|ed, _, _| ed.doc.dirty()));
    h.pass("reload_invalid_encoding_protects_text_and_preserves_cursor_on_retry");
    Ok(())
}

fn export_preferences(h: &mut Harness) -> anyhow::Result<()> {
    use milktown::export::profiles;
    let previous = h.win;
    h.win = h.cx.open_window(size(px(720.), px(480.)), |w, cx| {
        cx.new(|ctx| Editor::new(Start::Settings, w, ctx))
    })?;
    h.draw();
    h.click(65., 243., false);
    h.click(244., 73., false);
    h.act("preset:choose:marginType:Custom");
    h.click(510., 151., false);
    h.key("cmd-a");
    h.text("16");
    h.key("enter");
    assert_eq!(
        h.apply(|ed, _, _| ed.prefs.scoped("pdf").number("marginTop")),
        16
    );
    h.click(543., 151., false);
    assert_eq!(
        h.apply(|ed, _, _| ed.prefs.scoped("pdf").number("marginTop")),
        17
    );
    h.click(241., 459., false);
    let original = h.apply(|ed, _, _| profiles::list(&ed.prefs));
    h.apply(|ed, w, cx| ed.command("escape", w, cx));
    h.win = previous;
    // Reopen the pane for add, rename and delete. The general editor test mode
    // uses temporary settings and should never write the user's preferences.
    h.win = h.cx.open_window(size(px(720.), px(480.)), |w, cx| {
        cx.new(|ctx| Editor::new(Start::Settings, w, ctx))
    })?;
    h.draw();
    h.click(63., 245., false);
    h.click(223., 458., false);
    h.click(351., 150., false);
    h.key("down");
    h.key("enter"); // HTML
    h.click(440., 209., false);
    h.key("cmd-a");
    h.text("阅读版");
    h.key("enter");
    let entries = h.apply(|ed, _, _| profiles::list(&ed.prefs));
    let added = entries.last().unwrap().clone();
    assert_eq!(entries.len(), original.len() + 1);
    assert_eq!((&*added.kind, &*added.name), ("html", "阅读版"));
    h.act("preset:edit:htmlSidebar");
    assert!(
        h.apply(|ed, _, _| ed.prefs.scoped(&added.id).on("htmlSidebar")
            && !ed.prefs.scoped("html").on("htmlSidebar"))
    );
    h.click(300., 458., false);
    h.click(339., 458., false);
    h.key("cmd-a");
    h.text("HTML");
    h.key("enter");
    assert_eq!(
        h.apply(|ed, _, _| profiles::resolve(&ed.prefs, &added.id).unwrap().name),
        "阅读版"
    );
    h.key("cmd-a");
    h.text("发布文档");
    h.key("enter");
    h.apply(|ed, _, _| {
        let list = profiles::list(&ed.prefs);
        let item = &list[list.len() - 2];
        assert_eq!(item.name, "发布文档");
        assert_eq!(item.id, added.id);
        assert!(ed.prefs.scoped(&item.id).on("htmlSidebar"));
    });
    h.click(241., 459., false);
    h.key("escape");
    assert!(h.apply(|ed, _, _| profiles::resolve(&ed.prefs, &added.id).is_some()));
    h.click(241., 459., false);
    h.key("enter");
    assert_eq!(h.apply(|ed, _, _| profiles::list(&ed.prefs)), original);
    h.apply(|ed, w, cx| ed.command("escape", w, cx));
    h.win = previous;
    h.pass("gpui_export_settings_scoped_number_and_stepper");
    h.pass("gpui_export_presets_templates_move_duplicate_rename_cancel_remove");
    Ok(())
}

fn code_preferences(h: &mut Harness) -> anyhow::Result<()> {
    let previous = h.win;
    h.win = h.cx.open_window(size(px(822.), px(560.)), |w, cx| {
        cx.new(|ctx| Editor::new(Start::Blank, w, ctx))
    })?;
    let reset = |h: &mut Harness, text: &str| {
        h.apply(|ed, _, _| ed.doc.select(0..ed.doc.len()));
        h.text(text)
    };
    h.act("set:codeLang:rust");
    h.act("set:codeApply:Markdown");
    reset(h, "```");
    h.key("enter");
    assert_eq!(h.source(), "```rust\n\n```");
    assert_eq!(h.apply(|ed, _, _| ed.doc.cursor()), 8);
    h.key("backspace");
    assert_eq!(h.source(), "```\n\n```");
    h.key("cmd-shift-z");
    assert_eq!(h.source(), "```rust\n\n```");
    h.key("cmd-z");
    assert_eq!(h.source(), "```\n\n```");
    h.key("cmd-z");
    assert_eq!(h.source(), "```");
    reset(h, "line");
    h.act("code-block");
    assert!(!h.source().contains("```rust"));
    reset(h, "~~~python");
    h.key("enter");
    assert_eq!(h.source(), "~~~python\n\n~~~");
    h.act("set:codeLang:Last Used");
    h.act("set:codeApply:Menu");
    reset(h, "text");
    h.act("code-block");
    assert!(h.source().contains("```python\n"));
    reset(h, "```");
    h.key("enter");
    assert_eq!(h.source(), "```\n\n```");
    h.pass("code_default_language_shortcut_and_markdown_last_used_backspace_undo");
    h.act("set:codeIndent:2");
    h.act("set:indent:4");
    reset(h, "```rust\nfn test() {}\n```");
    h.act("goto:19");
    h.key("enter");
    assert_eq!(h.source(), "```rust\nfn test() {\n  \n}\n```");
    h.key("tab");
    assert!(h.source().contains("{\n    \n}"));
    reset(h, "```rust\n\tlet value = 1;\n```");
    h.act("goto:8");
    let advance = |h: &mut Harness| h.apply(|ed, _, _| ed.page.caret(9).x - ed.page.caret(8).x);
    let narrow = advance(h);
    h.act("set:codeIndent:8");
    assert!(
        narrow > 4. && (advance(h) / narrow - 4.).abs() < 0.1,
        "tab advance {narrow}"
    );
    h.key("right");
    assert_eq!(h.apply(|ed, _, _| ed.doc.cursor()), 9);
    h.key("backspace");
    assert_eq!(h.source(), "```rust\nlet value = 1;\n```");
    h.key("cmd-z");
    assert!(h.source().contains("\tlet"));
    reset(h, "p");
    h.act("bottom-doc");
    h.key("tab");
    assert_eq!(h.source(), "p    ");
    h.pass("code_tab_stops_mapped_to_one_source_byte_and_separate_paragraph_indent");
    h.apply(|_, w, _| w.remove_window());
    h.win = previous;
    Ok(())
}

fn markdown_preferences(h: &mut Harness) -> anyhow::Result<()> {
    let previous = h.win;
    h.win = h.cx.open_window(size(px(720.), px(480.)), |w, cx| {
        cx.new(|ctx| Editor::new(Start::Settings, w, ctx))
    })?;
    h.draw();
    h.click(69., 209., false);
    h.click(417., 144., false);
    h.key("down");
    h.key("enter");
    assert_eq!(
        h.apply(|ed, _, _| ed.prefs.get("headingStyle").to_owned()),
        "setext"
    );
    h.click(237., 117., false);
    assert!(h.apply(|ed, _, _| ed.prefs.on("strict")));
    h.click(570., 432., false);
    h.click(378., 90., false);
    h.key("down");
    h.key("enter");
    h.click(180., 220., false);
    h.click(417., 250., false);
    h.key("cmd-a");
    h.text("9000");
    h.key("enter");
    assert_eq!(h.apply(|ed, _, _| ed.prefs.number("ganttPad")), 75);
    h.key("escape");
    assert!(!h.apply(|ed, _, _| ed.prefs.on("mermaidNumbers")));
    assert_eq!(
        h.apply(|ed, _, _| ed.theme.diagram_align),
        milktown::table::Align::Center
    );
    h.click(570., 432., false);
    h.click(378., 90., false);
    h.key("up");
    h.key("enter");
    h.click(180., 220., false);
    h.click(417., 250., false);
    h.key("cmd-a");
    h.text("145");
    h.click(500., 303., false);
    assert_eq!(h.apply(|ed, _, _| ed.prefs.number("ganttPad")), 145);
    assert!(h.apply(|ed, _, _| ed.prefs.on("mermaidNumbers")));
    assert_eq!(
        h.apply(|ed, _, _| ed.theme.diagram_align),
        milktown::table::Align::Left
    );
    h.pass("gpui_markdown_diagram_options_validation_cancel_and_apply");
    h.click(235., 274., false);
    h.click(235., 404., false);
    assert!(!h.apply(|ed, _, _| ed.prefs.on("autoLinks") || ed.prefs.on("alerts")));
    h.scroll_settings(453.);
    h.click(233., 122., false);
    assert!(h.apply(|ed, _, _| ed.prefs.on("remap")));
    h.click(232., 212., false);
    assert!(!h.apply(|ed, _, _| ed.prefs.on("codeWrap")));
    h.click(589., 294., false);
    h.key("down");
    h.key("enter");
    assert_eq!(
        h.apply(|ed, _, _| ed.prefs.get("codeLang").to_owned()),
        "Last Used"
    );
    h.click(589., 294., false);
    h.key("down");
    h.key("enter");
    h.key("cmd-a");
    h.text("ocaml");
    h.key("enter");
    assert_eq!(
        h.apply(|ed, _, _| ed.prefs.code_language(false).to_owned()),
        "ocaml"
    );
    h.scroll_settings(142.);
    h.click(237., 271., false);
    h.click(237., 297., false);
    assert!(h.apply(|ed, _, _| ed.prefs.on("latexDelimiters") && !ed.prefs.on("codeMath")));
    h.click(603., 422., false);
    h.key("up");
    h.key("enter");
    assert_eq!(
        h.apply(|ed, _, _| ed.prefs.get("mathHTML").to_owned()),
        "MathML"
    );
    h.scroll_settings(255.);
    h.click(563., 336., false);
    h.key("up");
    h.key("enter");
    assert!(h.apply(|ed, _, _| ed.prefs.on("exportBreak")));
    h.pass("gpui_markdown_scroll_popup_custom_code_and_separate_export_settings");
    h.win = previous;
    Ok(())
}

fn image_preferences(h: &mut Harness) -> anyhow::Result<()> {
    let previous = h.win;
    h.win = h.cx.open_window(size(px(720.), px(480.)), |w, cx| {
        cx.new(|ctx| Editor::new(Start::SettingsAt(2), w, ctx))
    })?;
    h.draw();
    let read = |h: &mut Harness, key: &str| h.apply(|ed, _, _| ed.prefs.get(key).to_string());
    for preset in ["Current", "Assets", "Document", "Copy"] {
        h.click(280., 68., false);
        h.key("down");
        h.key("enter");
        assert_eq!(read(h, "images"), preset);
    }
    let original = read(h, "imageFolder");
    h.click(279., 94., false);
    h.key("cmd-a");
    h.text("./assets name");
    h.key("enter");
    assert_eq!(read(h, "imageFolder"), "./assets name");
    h.click(645., 95., false);
    assert_eq!(read(h, "imageFolder"), original);
    h.click(392., 163., false);
    h.click(392., 189., false);
    assert_eq!(read(h, "applyLocal"), "false");
    assert_eq!(read(h, "applyRemote"), "true");
    h.click(237., 307., false);
    assert_eq!(read(h, "dotSlash"), "true");
    h.click(448., 404., false);
    h.key("down");
    h.key("down");
    h.key("down");
    h.key("enter");
    assert_eq!(read(h, "imageService"), "Picsee");
    h.scroll_settings(169.);
    h.click(471., 303., false);
    h.text("/tmp/unused-test-uploader");
    h.key("enter");
    assert_eq!(read(h, "uploader"), "/tmp/unused-test-uploader");
    h.click(272., 266., false);
    h.key("escape");
    h.pass("gpui_image_preferences_folder_reset_independent_rules_and_uploader");
    h.win = previous;
    Ok(())
}

fn pairing_and_copy(h: &mut Harness) -> anyhow::Result<()> {
    let previous = h.win;
    h.win = h.cx.open_window(size(px(825.), px(620.)), |w, cx| {
        cx.new(|ctx| Editor::new(Start::Blank, w, ctx))
    })?;
    h.draw();
    let clear = |h: &mut Harness| {
        h.key("cmd-a");
        h.text("");
    };
    h.act("set:pairMarkdown:false");
    h.text("*");
    assert_eq!(h.source(), "*");
    clear(h);
    h.text("(");
    assert_eq!(h.source(), "()");
    h.key("backspace");
    assert!(h.source().is_empty());
    h.act("set:pair:false");
    h.act("set:pairMarkdown:true");
    h.text("(");
    assert_eq!(h.source(), "(");
    clear(h);
    h.text("*");
    h.text("*");
    assert_eq!(h.source(), "****");
    h.text("中文🌈");
    h.text("*");
    h.text("*");
    assert_eq!(h.source(), "**中文🌈**");
    assert_eq!(h.apply(|ed, _, _| ed.doc.cursor()), h.source().len());
    clear(h);
    h.text("*");
    h.text(" ");
    h.text("task");
    assert_eq!(h.source(), "* task");
    clear(h);
    h.text("`");
    h.text("`");
    h.text("`");
    h.key("enter");
    assert_eq!(h.source(), "```\n\n```");
    clear(h);
    h.text("$");
    assert_eq!(h.source(), "$$");
    h.key("backspace");
    assert!(h.source().is_empty());
    h.act("set:math:false");
    h.text("$");
    assert_eq!(h.source(), "$");
    clear(h);
    h.text("🌳卷");
    h.apply(|ed, _, _| ed.doc.to(0, true));
    h.text("=");
    h.text("=");
    assert_eq!(h.source(), "==🌳卷==");
    assert_eq!(h.selected(), "🌳卷");
    assert!(h.apply(|ed, _, _| ed.doc.sel.head < ed.doc.sel.anchor));
    h.pass("gpui_pairing_independent_selection_wrapping_strong_list_math_and_fence");
    clear(h);
    h.act("set:emojiComplete:false");
    h.text(":smile");
    h.key("enter");
    assert_eq!(h.source(), ":smile\n\n");
    clear(h);
    h.act("set:emojiComplete:true");
    h.text(":smile");
    h.key("enter");
    assert!(
        h.source().starts_with(":smile") && h.source().ends_with(":"),
        "{}",
        h.source()
    );
    clear(h);
    h.text("# Header\n\n> Quote\n\n- Item");
    h.act("set:sourceOnFocus:true");
    for n in [0, 2, 4] {
        let start = h.apply(|ed, _, _| ed.doc.line_bounds(n).start);
        h.act(&format!("goto:{}", start + 3));
        let projected =
            h.apply(|ed, _, _| ed.page.row_at(start + 3).unwrap().projection.text.clone());
        assert_eq!(
            projected,
            h.apply(|ed, _, _| ed.doc.index.lines[n].raw.clone())
        );
    }
    h.pass("gpui_emoji_completion_toggle_and_source_on_focus");
    clear(h);
    h.act("set:copySource:true");
    let src = "first\r\n# 第二行\nlast";
    h.text(src);
    h.act("goto:9");
    h.key("cmd-c");
    assert_eq!(mac::call("paste", json!({}))["markdown"], "# 第二行\n");
    h.key("cmd-x");
    assert_eq!(h.source(), "first\r\nlast");
    h.key("cmd-z");
    assert_eq!(h.source(), src);
    h.act("goto:1");
    h.key("cmd-x");
    assert_eq!(mac::call("paste", json!({}))["markdown"], "first\r\n");
    assert_eq!(h.source(), "# 第二行\nlast");
    h.key("cmd-z");
    h.key("cmd-down");
    h.key("cmd-x");
    assert_eq!(h.source(), "first\r\n# 第二行");
    h.key("cmd-z");
    h.act("set:copyLine:false");
    mac::clipboard("keep", None);
    h.act("goto:2");
    h.act("copy");
    h.act("cut");
    assert_eq!(mac::call("paste", json!({}))["text"], "keep");
    assert_eq!(h.source(), src);
    h.pass("gpui_copy_cut_logical_line_mixed_endings_last_line_undo_and_disabled");
    h.win = previous;
    Ok(())
}

fn appearance_and_launch(h: &mut Harness) -> anyhow::Result<()> {
    let previous = h.win;
    h.win = h.cx.open_window(size(px(720.), px(480.)), |w, cx| {
        cx.new(|ctx| Editor::new(Start::Settings, w, ctx))
    })?;
    h.draw();
    h.click(51., 317., false);
    h.click(411., 66., false);
    h.key("down");
    h.key("enter");
    assert_eq!(
        h.apply(|ed, _, _| ed.prefs.get("launch").to_owned()),
        "Recent"
    );
    h.click(236., 133., false);
    assert!(h.apply(|ed, _, _| ed.prefs.on("quitLast")));
    h.act("set:launch:Custom");
    h.click(421., 100., false);
    h.text("/tmp");
    h.key("enter");
    assert_eq!(
        h.apply(|ed, _, _| milktown::editor::initial_path(&ed.prefs)),
        Some(std::path::PathBuf::from("/tmp"))
    );
    h.click(236., 166., false);
    assert!(!h.apply(|ed, _, _| ed.prefs.on("quitLast")));
    h.pass("gpui_general_select_launch_mode_and_custom_folder_shifted_controls");

    h.click(52., 282., false);
    h.click(419., 66., false);
    let size_value = h.apply(|ed, _, _| ed.prefs.number("fontSize"));
    assert!((9..=60).contains(&size_value));
    h.click(581., 62., false);
    assert_eq!(
        h.apply(|ed, _, _| ed.prefs.number("fontSize")),
        size_value + 1
    );
    h.click(238., 67., false);
    assert_eq!(h.apply(|ed, _, _| ed.prefs.number("fontSize")), 0);
    h.click(589., 160., false);
    h.key("down");
    h.key("enter");
    assert_eq!(h.apply(|ed, _, _| ed.prefs.number("speed")), 120);
    h.click(383., 164., false);
    assert_eq!(h.apply(|ed, _, _| ed.prefs.number("speed")), 119);
    h.click(237., 347., false);
    assert!(h.apply(|ed, _, _| ed.prefs.on("follow")));
    h.pass("gpui_appearance_size_stepper_speed_presets_theme_follow");

    h.click(55., 136., false);
    h.click(237., 146., false);
    h.click(237., 251., false);
    assert!(!h.apply(|ed, _, _| ed.prefs.on("prettyIndent")));
    assert!(h.apply(|ed, _, _| ed.prefs.on("pairMarkdown")));
    h.scroll_settings(312.);
    h.click(237., 270., false);
    assert!(!h.apply(|ed, _, _| ed.prefs.on("centerCaret")));
    h.pass("gpui_editor_pairing_and_typewriter_settings_scroll");

    h.win = h.cx.open_window(size(px(800.), px(620.)), |w, cx| {
        cx.new(|ctx| Editor::new(Start::Blank, w, ctx))
    })?;
    h.draw();
    h.text("100. 中");
    h.act("set:indent:2");
    h.act("set:prettyIndent:false");
    h.key("shift-enter");
    assert_eq!(h.source(), "100. 中\n  ");
    h.key("cmd-z");
    h.act("set:strict:true");
    h.key("shift-enter");
    assert_eq!(h.source(), "100. 中\n     ");
    h.key("cmd-a");
    h.text(&"每一段都有中文。\n\n".repeat(48));
    h.act("goto:0");
    h.act("writer");
    let y = |h: &mut Harness| {
        h.apply(|ed, w, cx| {
            ed.bounds_for_range(0..1, Bounds::default(), w, cx)
                .unwrap()
                .origin
                .y
        })
    };
    let centered = y(h);
    h.act("set:centerCaret:false");
    let top = y(h);
    assert!(
        centered > px(224.) && top < px(138.),
        "center {centered:?} top {top:?}"
    );
    h.act("set:centerCaret:true");
    assert_eq!(y(h), centered);
    h.pass("typewriter_first_line_position_and_strict_soft_indent_priority");

    h.act("writer");
    h.key("cmd-a");
    h.text(r"\[");
    h.act("set:latexDelimiters:true");
    h.key("enter");
    assert_eq!(h.source(), "\\[\n\n\\]");
    h.text("x^2");
    h.act("math-block");
    assert_eq!(h.source(), "x^2");
    h.key("cmd-z");
    assert_eq!(h.source(), "\\[\nx^2\n\\]");
    h.act("source");
    h.act("source");
    assert_eq!(h.source(), "\\[\nx^2\n\\]");
    h.pass("gpui_latex_block_autoclose_remove_undo_and_source_roundtrip");
    h.win = previous;
    Ok(())
}

fn copy_presets(
    h: &mut Harness,
    home: &std::path::Path,
    sample: &std::path::Path,
) -> anyhow::Result<()> {
    let prev = h.win;
    let folder = home.join("文档目录");
    fs::create_dir(&folder)?;
    let doc = folder.join("天 空.md");
    fs::write(&doc, "")?;
    let external = home.join("cover PNG.png");
    fs::copy(sample, &external)?;
    let bytes = fs::read(sample)?;
    h.win = h.cx.open_window(size(px(840.), px(540.)), |w, cx| {
        cx.new(|ctx| Editor::new(Start::Path(doc), w, ctx))
    })?;
    h.draw();
    h.act("set:dotSlash:true");
    h.act("set:relative:true");
    h.act("set:encodeImage:true");
    h.act("set:imageFolder:./Custom.Name");
    for (action, sub) in [
        ("Current", ""),
        ("Assets", "assets/"),
        ("Document", "天 空.assets/"),
        ("Copy", "Custom.Name/"),
    ] {
        h.act(&format!("set:images:{action}"));
        h.apply(|ed, w, cx| ed.insert_file(&external, w, cx));
        h.draw();
        let dir = folder.join(sub);
        assert_eq!(fs::read(dir.join("cover PNG.png"))?, bytes);
        assert_eq!(
            h.source(),
            format!(
                "![cover PNG.png](./{}cover%20PNG.png)",
                sub.replace(' ', "%20")
            )
        );
        h.key("cmd-z");
        assert!(h.source().is_empty());
        h.apply(|ed, w, cx| ed.insert_file(&dir.join("cover PNG.png"), w, cx));
        h.draw();
        h.key("cmd-z");
        assert!(!dir.join("cover PNG-1.png").exists());
    }
    h.act("set:images:Assets");
    fs::write(folder.join("assets/cover PNG.png"), b"original")?;
    h.apply(|ed, w, cx| ed.insert_file(&external, w, cx));
    h.draw();
    assert_eq!(fs::read(folder.join("assets/cover PNG.png"))?, b"original");
    assert!(h.source().contains("./assets/cover%20PNG") && !h.source().contains("PNG.png)"));
    h.key("cmd-z");
    h.act("set:applyLocal:false");
    h.apply(|ed, w, cx| ed.insert_file(&external, w, cx));
    h.draw();
    assert!(h.source().ends_with("(../cover%20PNG.png)"));
    h.pass("image_local_insert_current_shared_per_document_and_custom_destinations");
    h.win = prev;
    Ok(())
}

fn escape_completion(h: &mut Harness) -> anyhow::Result<()> {
    let previous = h.win;
    h.win = h.cx.open_window(size(px(800.), px(520.)), |w, cx| {
        cx.new(|ctx| Editor::new(Start::Blank, w, ctx))
    })?;
    h.draw();
    let reset = |h: &mut Harness, s: &str| {
        h.key("cmd-a");
        h.text(s)
    };
    h.act("set:emojiComplete:false");
    h.text(":smile");
    h.key("escape");
    h.key("tab");
    assert_eq!(h.source(), ":smile:");
    h.key("cmd-z");
    assert_eq!(h.source(), ":smile");
    h.key("escape");
    h.key("escape");
    h.key("enter");
    assert_eq!(h.source(), ":smile\n\n");
    reset(h, r"\:smile");
    h.key("escape");
    h.key("enter");
    assert_eq!(h.source(), "\\:smile\n\n");
    reset(h, "```text\n:smile\n```");
    h.act("goto:14");
    h.key("escape");
    h.key("enter");
    assert!(h.source().contains(":smile\n\n```"));
    h.pass("escape_manual_emoji_completion_toggle_and_skip_code_and_escape");

    h.key("cmd-a");
    assert_eq!(h.selected(), ":smile\n");
    reset(h, "α $x^2$ then $y$");
    assert_eq!(h.source(), "α $x^2$ then $y$");
    h.act("goto:5");
    h.act("set:mathPreview:false");
    let preview = |h: &mut Harness| h.apply(|ed, _, _| ed.page.preview.is_some());
    assert!(!preview(h));
    h.key("escape");
    assert!(preview(h));
    h.key("left");
    assert!(preview(h));
    h.key("right");
    h.text("+z");
    assert!(preview(h));
    h.key("escape");
    assert!(!preview(h));
    h.key("escape");
    h.act("bottom-doc");
    assert!(!preview(h));
    h.act("goto:5");
    assert!(!preview(h));
    h.act("set:mathPreview:true");
    assert!(preview(h));
    h.key("escape");
    assert!(!preview(h));
    h.act("bottom-doc");
    assert!(preview(h));
    h.act("source");
    h.key("escape");
    assert!(!preview(h));
    h.act("source");
    assert!(preview(h));
    h.pass("escape_inline_preview_only_changes_active_formula_resets_on_exit");

    reset(h, ":smile");
    h.act("line-jump");
    h.key("escape");
    h.key("enter");
    assert_eq!(h.source(), ":smile\n\n");
    reset(h, "");
    h.apply(|ed, w, cx| {
        ed.replace_and_mark_text_in_range(None, ":smile", Some(6..6), w, cx);
        ed.command("escape", w, cx);
        assert_eq!(ed.marked_text_range(w, cx), Some(0..6));
        ed.replace_text_in_range(None, "微笑", w, cx);
    });
    h.draw();
    h.key("enter");
    assert_eq!(h.source(), "微笑\n\n");
    h.pass("escape_honors_dialog_and_ime_before_inline_suggestions");
    h.win = previous;
    Ok(())
}

fn reload_banner(h: &mut Harness) -> anyhow::Result<()> {
    let previous = h.win;
    h.win = h.cx.open_window(size(px(920.), px(600.)), |w, cx| {
        cx.new(|ctx| Editor::new(Start::Blank, w, ctx))
    })?;
    h.draw();
    let raw = r"若 \(α \ne 0\)，则 α² > 0";
    h.text(raw);
    h.key("cmd-a");
    let request = |h: &mut Harness, key: &str| {
        h.cx.update(|cx| {
            let rt = cx.global_mut::<Runtime>();
            rt.prefs.set(key, true);
            rt.generation += 1;
            cx.refresh_windows();
        });
        h.draw()
    };
    let active = |h: &mut Harness| {
        h.apply(|ed, _, _| {
            ed.doc.index.lines[0]
                .marks
                .iter()
                .any(|m| m.flags == milktown::markdown::MATH)
        })
    };
    request(h, "latexDelimiters");
    h.act("find");
    h.click(811., 49., false);
    h.act("escape");
    assert!(!active(h));
    h.click(873., 48., false);
    assert!(!active(h));
    request(h, "strict");
    h.click(815., 48., false);
    assert!(active(h));
    assert_eq!(h.source(), raw);
    h.key("cmd-z");
    assert!(h.source().is_empty());
    h.pass("gpui_reload_dismiss_find_precedence_reopen_apply_and_undo");
    h.win = previous;
    Ok(())
}

fn pandoc_features(h: &mut Harness, dir: &std::path::Path, tool: &str) -> anyhow::Result<()> {
    use milktown::export::profiles::Profile;
    use std::{io::Write, process::Stdio};
    let run = |p: &Prefs, kind: &str, source: &str| -> anyhow::Result<String> {
        let profile = Profile {
            id: "user42".into(),
            kind: kind.to_owned(),
            name: "".to_string(),
        };
        let output = dir.join("semantic.txt");
        let mut cmd = profile
            .program(p, tool, None, &output)
            .map_err(anyhow::Error::msg)?;
        let mut proc = cmd.stdin(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
        proc.stdin
            .take()
            .unwrap()
            .write_all(profile.input(source.into(), p).as_bytes())?;
        let result = proc.wait_with_output()?;
        anyhow::ensure!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        Ok(fs::read_to_string(output)?)
    };
    let mut p = Prefs::default();
    p.set("math", true);
    p.set("latexDelimiters", true);
    p.set("highlight", true);
    p.set("markdownIndent", "preserve");
    let s = "[toc]\n\n#Title\n\n## Part\n\nA ==highlight== and \\(x+1\\).\n\n## Part\n\n```text\n[toc]\n```\n";
    for (kind, to, marker) in [
        ("tex", "latex", "\\tableofcontents"),
        ("wiki", "mediawiki", "__TOC__"),
        ("pandoc", "html", r##"href="#part-1""##),
        ("markdown", "gfm", "[toc]"),
        ("pandoc", "native", "Link "),
    ] {
        p.set("pandocTarget", to);
        p.set("markdownSpec", to);
        let result = run(&p, kind, s)?;
        assert!(result.contains(marker), "missing {marker} in {result}");
        if to == "html" {
            assert!(
                result.contains("<mark>highlight</mark>")
                    && result.contains("<h2 id=\"part-1\">")
                    && result.contains("[toc]"),
                "{result}"
            );
        }
    }
    h.pass("pandoc_toc_tex_wiki_html_gfm_native_duplicate_headings_and_code");
    p.set("markdownSpec", "markdown");
    p.set("markdownRefs", true);
    p.set("markdownWebTex", true);
    let s = "# First\n\nA [site](https://example.com) and $x$ plus a note[^1].\n\nLater text\n\n# Last\n\nTail\n\n[^1]: Footnote body.\n";
    for loc in ["block", "section", "document"] {
        p.set("markdownLocation", loc);
        let r = run(&p, "markdown", s)?;
        assert!(
            r.contains("[site]: https://example.com") && r.contains("![x]"),
            "{r}"
        );
        let note = r.find("Footnote body.").unwrap();
        let later = r.find("Later text").unwrap();
        let tail = r.find("Tail").unwrap();
        assert!(
            match loc {
                "block" => note < later,
                "section" => note > later && note < tail,
                _ => note > tail,
            },
            "{loc} {r}"
        );
    }
    h.pass("pandoc_reference_link_and_footnote_placement_all_three_modes_webtex");
    Ok(())
}

fn layout_stability_and_table_wrap(h: &mut Harness) -> anyhow::Result<()> {
    let previous = h.win;
    h.win = h.cx.open_window(size(px(960.), px(700.)), |w, cx| {
        cx.new(|ctx| Editor::new(Start::Blank, w, ctx))
    })?;
    h.draw();
    h.act("theme:GitHub");
    h.act("set:size:0");
    let sample = "\
## 0. 通用说明\n\
\n\
### 0.1 响应结构\n\
\n\
失败时 `status` 非 200，`message` 为可直接提示用户的文案。\n\
\n\
### 0.2 数据口径\n\
\n\
| 项 | 说明 |\n\
| --- | --- |\n\
| `annualRate` | 年利率，小数存储与传输：`0.031200` = 3.12%。页面展示 = 值 × 100，保留 4 位小数；新增输入最多 6 位小数（对应百分数 4 位） |\n\
| `effectiveStart` | 生效起期 `YYYY-MM-DD` |\n\
| `effectiveEnd` | 生效止期 `YYYY-MM-DD`；`null` 表示长期有效，页面展示为 `-` |\n\
| 状态 `status` | 后端按当天日期推导，只需展示：`未生效` / `生效中` / `已失效` |\n\
| `deletable` | 后端计算，控制列表【删除】按钮是否可用 |\n\
\n\
---\n\
\n\
## 1. 分页查询活期利率\n\
\n\
后续段落一\n\n后续段落二\n\n后续段落三\n\n后续段落四\n\n后续段落五\n\n后续段落六\n\n后续段落七\n\n后续段落八\n\n后续段落九\n\n后续段落十";
    h.text(sample);
    h.act("goto:0");

    let (baseline, rule_line, rule_start, h3_pos, gap_points, rule_band, h2_end) =
        h.apply(|ed, w, cx| {
            layout_parity(ed, w);
            let line_box = |ed: &mut Editor, n: usize, w: &mut Window, cx: &mut Context<Editor>| {
                let p = ed.doc.content_position(ed.doc.index.lines[n].start);
                let u = ed.doc.to_utf16(p);
                let b = ed.bounds_for_range(u..u, Bounds::default(), w, cx).unwrap();
                (
                    f32::from(b.origin.x),
                    f32::from(b.origin.y),
                    f32::from(b.size.height),
                )
            };
            let rule_line = ed
                .doc
                .index
                .lines
                .iter()
                .position(|l| l.kind == milktown::markdown::Kind::Rule)
                .unwrap();
            let rule_start = ed.doc.index.lines[rule_line].start;
            let rule_row = ed
                .page
                .rows
                .iter()
                .find(|r| r.logical == rule_line)
                .expect("inactive rule has a full-height hit row");
            assert!(
                rule_row.rect.h >= 20.,
                "rule row height {}",
                rule_row.rect.h
            );
            // Block-separator empty lines must not emit hit rows when inactive.
            for sep in [1usize, 3, 5, 7, rule_line - 1, rule_line + 1] {
                assert!(
                    !ed.page.rows.iter().any(|r| r.logical == sep),
                    "separator line {sep} should not emit a hit row"
                );
            }
            let (hx, hy, hh) = line_box(ed, 6, w, cx);
            let (rx, ry, rh) = line_box(ed, rule_line, w, cx);
            let scroll = ed.page.positions[0] - line_box(ed, 0, w, cx).1;
            let gap_points: Vec<(usize, f32, f32)> = [1usize, 5, 7, rule_line - 1, rule_line + 1]
                .into_iter()
                .map(|sep| {
                    let y = (ed.page.positions[sep] + ed.page.positions[sep + 1]) * 0.5 - scroll;
                    (sep, hx + 8., y)
                })
                .collect();
            (
                ed.page.positions.clone(),
                rule_line,
                rule_start,
                (hx + 8., hy + hh * 0.5),
                gap_points,
                (rx + 40., ry, rh),
                ed.doc.index.lines[0].end(),
            )
        });

    // Clicking inside inter-block margins snaps to a real adjacent block with a full-height caret
    // and never shifts layout or spawns a stubby separator caret.
    for (sep, x, y) in gap_points {
        h.click(x, y, false);
        h.apply(|ed, w, _| {
            let line = ed.doc.line(ed.doc.cursor());
            assert_ne!(line, sep, "clicked gap landed on separator line {sep}");
            assert_ne!(
                ed.doc.index.lines[line].kind,
                milktown::markdown::Kind::Empty
            );
            assert!(
                ed.page.caret(ed.doc.cursor()).h >= 20.,
                "caret too short on line {line}"
            );
            assert_eq!(ed.page.positions, baseline);
            layout_parity(ed, w);
        });
    }

    // Arrow keys skip block-separator empty lines; Enter creates a full-height blank paragraph
    // and Backspace removes it without stranding the caret on the separator.
    h.act("goto:0");
    h.key("down");
    assert_eq!(h.apply(|ed, _, _| ed.doc.line(ed.doc.cursor())), 2);
    h.key("up");
    assert_eq!(h.apply(|ed, _, _| ed.doc.line(ed.doc.cursor())), 0);
    h.act(&format!("goto:{h2_end}"));
    h.key("right");
    assert_eq!(h.apply(|ed, _, _| ed.doc.line(ed.doc.cursor())), 2);
    h.key("left");
    assert_eq!(h.apply(|ed, _, _| ed.doc.cursor()), h2_end);
    h.key("enter");
    h.apply(|ed, w, _| {
        assert_eq!(ed.doc.line(ed.doc.cursor()), 2);
        assert_eq!(ed.doc.index.lines[2].kind, milktown::markdown::Kind::Empty);
        assert!(
            ed.page.caret(ed.doc.cursor()).h >= 24.,
            "explicit blank paragraph caret height {}",
            ed.page.caret(ed.doc.cursor()).h
        );
        layout_parity(ed, w);
    });
    h.key("backspace");
    h.apply(|ed, w, _| {
        assert_eq!(ed.doc.cursor(), h2_end);
        assert_eq!(ed.page.positions, baseline);
        layout_parity(ed, w);
    });

    // Clicking anywhere in the horizontal rule band (not only the 2px stroke) focuses it in place
    // without jumping the scroll position.
    for dy in [3., rule_band.2 - 3.] {
        h.click(h3_pos.0, h3_pos.1, false);
        h.click(rule_band.0, rule_band.1 + dy, false);
        h.apply(|ed, w, cx| {
            assert_eq!(ed.doc.cursor(), rule_start);
            assert_eq!(ed.doc.line(ed.doc.cursor()), rule_line);
            assert!(
                ed.page
                    .rows
                    .iter()
                    .any(|r| r.logical == rule_line && r.projection.text == "---")
            );
            assert_eq!(ed.page.positions, baseline);
            let u = ed.doc.to_utf16(rule_start);
            let after_y = f32::from(
                ed.bounds_for_range(u..u, Bounds::default(), w, cx)
                    .unwrap()
                    .origin
                    .y,
            );
            assert!(
                (after_y - rule_band.1).abs() < 1.,
                "clicking rule jumped scroll: before={} after={after_y}",
                rule_band.1
            );
            layout_parity(ed, w);
        });
    }

    // Narrow table column keeps `effectiveStart` unbroken on one line at 856pt and 960pt.
    h.key("cmd-up");
    h.apply(|ed, window, _| {
        let mut media = milktown::media::Media::default();
        let mut engine = milktown::layout::Typesetter {
            window,
            doc: &ed.doc,
            theme: &ed.theme,
            prefs: &ed.prefs,
            mode: ed.modes,
            media: &mut media,
            path: None,
        };
        let eff_line = ed
            .doc
            .index
            .lines
            .iter()
            .position(|l| l.raw.contains("effectiveStart"))
            .unwrap();
        for width in [856., 960.] {
            let page = engine.build(width);
            let cells: Vec<&str> = page
                .rows
                .iter()
                .filter(|r| r.logical == eff_line)
                .map(|r| r.projection.text.as_str())
                .collect();
            assert_eq!(
                cells,
                vec!["effectiveStart", "生效起期 YYYY-MM-DD"],
                "effectiveStart wrapped at width {width}"
            );
        }
    });

    // Extreme unbreakable tokens in every column still stay bounded and finite.
    h.key("cmd-a");
    let extreme = format!(
        "| {} | {} |\n| --- | --- |\n| {} | {} |",
        "A".repeat(80),
        "B".repeat(80),
        "x".repeat(80),
        "y".repeat(80),
    );
    h.text(&extreme);
    h.apply(|ed, w, _| {
        layout_parity(ed, w);
        assert!(
            ed.page
                .rows
                .iter()
                .all(|r| r.rect.w.is_finite() && r.rect.w > 0.)
        );
    });
    h.pass("empty_separator_stability_rule_full_row_hit_and_table_min_content");
    h.win = previous;
    Ok(())
}

fn online_update_flow(h: &mut Harness, home: &std::path::Path) -> anyhow::Result<()> {
    use std::{
        io::{Read, Write},
        net::TcpListener,
        os::unix::fs::PermissionsExt,
        process::Command,
        sync::atomic::{AtomicBool, Ordering},
        thread,
    };

    struct EnvGuard;
    impl Drop for EnvGuard {
        fn drop(&mut self) {
            unsafe {
                std::env::remove_var("MILKTOWN_UPDATE_URL");
                std::env::remove_var("MILKTOWN_UPDATE_TARGET");
            }
        }
    }

    let previous = h.win;
    h.win = h.cx.open_window(size(px(900.), px(640.)), |w, cx| {
        cx.new(|ctx| Editor::new(Start::Blank, w, ctx))
    })?;
    h.draw();

    let work = home.join("update-test");
    fs::create_dir_all(&work)?;
    let make_bundle = |parent: &std::path::Path, version: &str| -> anyhow::Result<PathBuf> {
        let app = parent.join("Milktown.app");
        let macos = app.join("Contents/MacOS");
        fs::create_dir_all(&macos)?;
        let plist = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "https://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>io.milktown.editor</string>
<key>CFBundleExecutable</key><string>milktown</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>{version}</string>
</dict></plist>"#
        );
        fs::write(app.join("Contents/Info.plist"), plist)?;
        let exe = macos.join("milktown");
        fs::copy("/usr/bin/true", &exe)?;
        fs::set_permissions(&exe, fs::Permissions::from_mode(0o755))?;
        anyhow::ensure!(
            Command::new("/usr/bin/codesign")
                .args(["--sign", "-", "--timestamp=none", "--force"])
                .arg(&app)
                .status()?
                .success()
        );
        Ok(app)
    };
    let src_dir = work.join("src");
    fs::create_dir_all(&src_dir)?;
    let built = make_bundle(&src_dir, "9.9.9")?;
    let zip_path = work.join("Milktown-arm64.zip");
    anyhow::ensure!(
        Command::new("/usr/bin/ditto")
            .args(["-c", "-k", "--keepParent"])
            .arg(&built)
            .arg(&zip_path)
            .status()?
            .success()
    );
    let zip_bytes = fs::read(&zip_path)?;
    let sha = milktown::update::sha256_bytes(&zip_bytes);
    let install_dir = work.join("install");
    fs::create_dir_all(&install_dir)?;
    let target_app = make_bundle(&install_dir, milktown::update::CURRENT_VERSION)?;

    let listener = TcpListener::bind(("127.0.0.1", 0))?;
    listener.set_nonblocking(true)?;
    let base = format!("http://{}", listener.local_addr()?);
    let newer_json = format!(
        r#"{{"tag_name":"v9.9.9","name":"Milktown (v9.9.9)","draft":false,"prerelease":false,"html_url":"{base}/release","body":"- Online update test","assets":[{{"name":"Milktown-arm64.zip","size":{},"browser_download_url":"{base}/Milktown-arm64.zip"}},{{"name":"SHA256SUMS.txt","size":90,"browser_download_url":"{base}/SHA256SUMS.txt"}}]}}"#,
        zip_bytes.len()
    );
    let same_json = format!(
        r#"{{"tag_name":"v{}","name":"Milktown","draft":false,"prerelease":false,"html_url":"{base}/release","body":"","assets":[{{"name":"Milktown-arm64.zip","size":{},"browser_download_url":"{base}/Milktown-arm64.zip"}}]}}"#,
        milktown::update::CURRENT_VERSION,
        zip_bytes.len()
    );
    let sums = format!("{sha}  Milktown-arm64.zip\n");
    let running = Arc::new(AtomicBool::new(true));
    let srv_flag = running.clone();
    let srv_zip = zip_bytes.clone();
    let server = thread::spawn(move || {
        while srv_flag.load(Ordering::Relaxed) {
            let Ok((mut stream, _)) = listener.accept() else {
                thread::sleep(Duration::from_millis(2));
                continue;
            };
            stream.set_nonblocking(false).unwrap();
            let _ = stream.set_read_timeout(Some(Duration::from_millis(1000)));
            let mut buf = [0; 4096];
            let Ok(n) = stream.read(&mut buf) else {
                continue;
            };
            let req = String::from_utf8_lossy(&buf[..n]);
            let path = req.split_whitespace().nth(1).unwrap_or_default();
            let (ctype, body): (&str, &[u8]) = match path {
                "/latest-same" => ("application/json", same_json.as_bytes()),
                "/latest-new" => ("application/json", newer_json.as_bytes()),
                "/SHA256SUMS.txt" => ("text/plain", sums.as_bytes()),
                "/Milktown-arm64.zip" => ("application/zip", &srv_zip),
                _ => {
                    let _ = stream.write_all(
                        b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                    );
                    continue;
                }
            };
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(body);
        }
    });
    let _guard = EnvGuard;
    let wait_dialog = |h: &mut Harness, expected: &str| {
        for _ in 0..250 {
            mac::call("pump", json!({"seconds": 0.02}));
            h.apply(|ed, w, cx| ed.tick(w, cx));
            h.draw();
            if h.apply(|ed, _, _| ed.active_dialog().is_some_and(|(id, _)| id == expected)) {
                return true;
            }
        }
        false
    };

    unsafe {
        std::env::set_var("MILKTOWN_UPDATE_URL", format!("{base}/latest-same"));
        std::env::set_var("MILKTOWN_UPDATE_TARGET", &target_app);
    }
    h.act("check-update");
    assert!(wait_dialog(h, "info"), "expected up-to-date info dialog");
    h.act("accept");

    unsafe {
        std::env::set_var("MILKTOWN_UPDATE_URL", format!("{base}/latest-new"));
    }
    h.act("check-update");
    assert!(
        wait_dialog(h, "update-available"),
        "expected update-available dialog"
    );
    h.act("accept");
    assert!(
        wait_dialog(h, "update-ready"),
        "expected update-ready dialog after checksum + zip download + codesign verify"
    );
    h.act("escape");
    assert!(h.apply(|ed, _, _| ed.active_dialog().is_none()));
    // Re-invoking check-update while prepared reuses the verified staged update.
    h.act("check-update");
    assert!(
        h.apply(|ed, _, _| ed
            .active_dialog()
            .is_some_and(|(id, _)| id == "update-ready")),
        "expected cached update-ready dialog"
    );
    h.act("escape");

    running.store(false, Ordering::Relaxed);
    let _ = server.join();
    h.pass("gpui_online_update_check_checksums_download_and_verify");
    h.win = previous;
    Ok(())
}
