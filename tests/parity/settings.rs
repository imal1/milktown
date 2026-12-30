//! Preferences opened in an isolated editor window.
use super::files_picker::pick;
use super::{Editor, Harness, Start, px, size};
use gpui::AppContext;
use std::{fs, path::Path};

#[path = "settings_export.rs"]
mod export;

pub(super) fn exercise(h: &mut Harness, home: &Path) -> anyhow::Result<()> {
    let previous = h.win;
    h.win = h.cx.open_window(size(px(720.), px(480.)), |w, app| {
        app.new(|cx| Editor::new(Start::SettingsAt(6), w, cx))
    })?;
    h.draw();
    h.act("set:locale:English");
    let quit = |h: &mut Harness| h.apply(|ed, _, _| ed.prefs.on("quitLast"));
    let before = quit(h);
    h.click(696., 68., false);
    h.apply(|ed, _, _| assert_eq!(ed.active_dialog().unwrap().1, "On launch"));
    h.click(238., 133., false);
    assert_eq!(
        quit(h),
        before,
        "startup help should block the underlying control"
    );
    h.key("enter");
    h.click(238., 133., false);
    assert_ne!(quit(h), before);
    h.pass("settings_startup_help_blocks_changes_until_dismissed");
    help_links(h);
    export::exercise(h, home)?;
    folders(h, home)?;
    appearance(h);
    editing(h);
    reset(h);
    h.apply(|_, w, _| w.remove_window());
    h.win = h.cx.open_window(size(px(720.), px(480.)), |w, app| {
        app.new(|cx| Editor::new(Start::Blank, w, cx))
    })?;
    h.draw();
    superscript(h);
    h.apply(|_, w, _| w.remove_window());
    h.win = previous;
    Ok(())
}

fn help(h: &mut Harness, x: f32, y: f32, title: &str) {
    h.click(x, y, false);
    h.apply(|ed, _, _| assert_eq!(ed.active_dialog().map(|d| d.1), Some(title)));
    h.key("enter");
    h.apply(|ed, _, _| assert!(ed.active_dialog().is_none()));
}

fn help_links(h: &mut Harness) {
    h.act("set:locale:简体中文");
    for (query, title) in [
        ("saveOnSwitch", "切换文件时自动保存"),
        ("recent", "记录最近的文件和文件夹"),
        ("autoSave", "自动保存已编辑的文档"),
        ("recovery", "恢复未保存的草稿"),
        ("ctrlLink", "按住 ⌘ 点击链接"),
        ("pair", "自动配对括号与引号"),
        ("pdfOutline", "生成 PDF 大纲"),
    ] {
        h.click(70., 51., false);
        h.key("cmd-a");
        h.text(query);
        help(h, 696., 55., title);
    }
    h.pass("settings_search_help_matches_each_result_and_keeps_filter_editable");
    h.click(70., 281., false);
    assert_eq!(
        std::env::var("MILKTOWN_TEST_CLIPBOARD").as_deref(),
        Ok("isolated")
    );
    h.click(295., 265., false);
    assert!(h.apply(|ed, _, _| ed.active_dialog().is_none()));
    help(h, 696., 345., "跟随系统外观");
    h.click(70., 174., false);
    help(h, 320., 41., "插入图片时");
    help(h, 340., 182., "优先使用相对路径");
    help(h, 696., 235., "相对路径前加 ./");
    help(h, 696., 260., "对路径中的空格转义");
    help(h, 340., 300., "上传服务");
    h.scroll_settings(100.);
    help(h, 696., 421., "加载网络图片");
    assert!(!h.apply(|ed, _, _| ed.prefs.on("online")));
    h.pass("settings_image_and_appearance_help_leave_remote_images_disabled");
    h.click(70., 209., false);
    help(h, 696., 116., "严格 Markdown 模式");
    help(h, 696., 275., "自动链接");
    h.scroll_settings(453.);
    help(h, 310., 17., "智能标点");
    help(h, 696., 70., "智能引号");
    help(h, 696., 122., "解析时映射全角标点");
    help(h, 696., 240., "用 Shift+Tab 自动缩进选中的代码");
    h.scroll_settings(200.);
    help(h, 696., 265., r"在 \\ 处自动换行");
    help(h, 696., 291., "启用 Physics 物理公式扩展包");
    help(h, 696., 337., "公式自动编号");
    help(h, 696., 364., "复制或导出为 HTML（无样式）时");
    help(h, 315., 401., "保留单个换行符");
    help(h, 696., 427., "段落首行缩进");
    h.pass("settings_markdown_help_tracks_punctuation_code_math_and_line_breaks_after_scrolling");
}

fn folders(h: &mut Harness, home: &Path) -> anyhow::Result<()> {
    let root = home.join("写作");
    let photos = root.join("图片");
    fs::create_dir_all(&photos)?;
    let root = root.canonicalize()?;
    let photos = photos.canonicalize()?;
    h.click(60., 318., false);
    h.act("set:launch:Custom");
    pick(h, "general:folder", &[&root]);
    pick(h, "general:folder", &[]);
    h.click(60., 174., false);
    h.act("set:images:Copy");
    pick(h, "image-pref:folder", &[&photos]);
    pick(h, "image-pref:folder", &[]);
    h.apply(|ed, _, _| {
        assert_eq!(milktown::editor::initial_path(&ed.prefs), Some(root));
        assert_eq!(ed.prefs.image_copy_target(), photos.to_str());
    });
    h.pass("settings_pick_independent_launch_and_image_folders_then_cancel");
    h.act("set:imageService:PicGo");
    h.click(484., 470., false);
    h.key("cmd-a");
    h.text("39001");
    h.key("enter");
    h.act("set:imageService:iPic");
    h.scroll_settings(130.);
    let before = h.apply(|ed, _, _| ed.prefs.on("yamlCopy"));
    h.click(237., 395., false);
    h.apply(|ed, _, _| {
        assert_ne!(ed.prefs.on("yamlCopy"), before);
        assert_eq!(ed.prefs.get("imagePort"), "39001");
        assert_eq!(ed.prefs.get("uploader"), "");
    });
    h.pass("settings_service_change_moves_yaml_checkbox_and_preserves_the_port_without_uploading");
    Ok(())
}

fn appearance(h: &mut Harness) {
    h.click(63., 282., false);
    h.click(420., 67., false);
    h.click(581., 62., false);
    let size = h.apply(|ed, _, _| ed.prefs.number("fontSize"));
    h.click(420., 67., false);
    assert_eq!(h.apply(|ed, _, _| ed.prefs.number("fontSize")), size);
    h.scroll_settings(276.);
    for unit in ["Characters", "Lines", "Minutes", "Words"] {
        h.click(493., 313., false);
        h.key("down");
        h.key("enter");
        h.apply(|ed, _, _| assert_eq!(ed.prefs.get("unit"), unit));
    }
    h.click(449., 410., false);
    h.key("cmd-a");
    h.text("520");
    h.key("enter");
    h.act("theme:Night");
    h.apply(|ed, _, _| {
        assert_eq!(ed.theme.width, 520.);
        assert!(ed.theme.dark);
    });
    h.act("set:theme:GitHub");
    h.act("set:follow:true");
    h.apply(|ed, _, _| {
        assert_eq!(ed.prefs.theme(true), "Night");
        assert_eq!(ed.prefs.theme(false), "GitHub");
    });
    h.pass("settings_chinese_reading_units_width_and_separate_dark_theme");
}

fn editing(h: &mut Harness) {
    h.click(62., 137., false);
    h.click(258., 114., false);
    h.key("down");
    h.key("down");
    h.key("enter");
    assert_eq!(h.apply(|ed, _, _| ed.prefs.indent_size(false)), 0);
    h.click(62., 209., false);
    h.click(235., 116., false);
    h.click(65., 50., false);
    h.text("remap");
    h.click(237., 55., false);
    assert!(h.apply(|ed, _, _| ed.prefs.on("strict") && ed.prefs.on("remap")));
    h.click(62., 209., false);
    h.click(235., 116., false);
    h.click(65., 50., false);
    h.text("remap");
    h.click(237., 55., false);
    assert!(!h.apply(|ed, _, _| ed.prefs.on("remap")));
    h.pass("settings_strict_mode_locks_punctuation_remapping_even_in_search_results");

    h.click(65., 209., false);
    h.click(498., 208., false);
    h.key("down");
    h.key("enter");
    h.click(575., 432., false);
    h.click(180., 220., false);
    h.cx.update_window(h.win.into(), |_, w, cx| {
        w.simulate_mouse_move(gpui::point(px(407.), px(303.)), cx)
    })
    .unwrap();
    h.draw();
    h.click(407., 303., false);
    assert!(!h.apply(|ed, _, _| ed.prefs.on("mermaidNumbers")));
    h.scroll_settings(453.);
    h.click(556., 44., false);
    h.key("down");
    h.key("enter");
    h.click(546., 267., false);
    h.key("down");
    h.key("down");
    h.key("enter");
    h.act("edit-code-language");
    h.key("cmd-a");
    h.text("elixir");
    h.key("enter");
    h.click(533., 294., false);
    h.key("down");
    h.key("enter");
    h.apply(|ed, _, _| {
        assert_eq!(ed.prefs.get("orderedStyle"), "One");
        assert_eq!(ed.prefs.get("smartMode"), "Render");
        assert_eq!(ed.prefs.indent_size(true), 0);
        assert_eq!(ed.prefs.code_tab_stop(), 4);
        assert_eq!(ed.prefs.get("codeLang"), "bash");
    });
    h.pass("settings_independent_tab_indents_smart_rendering_and_custom_language_menu");

    h.click(549., 321., false);
    h.key("down");
    h.key("down");
    h.key("enter");
    h.apply(|ed, _, _| {
        assert_eq!(ed.prefs.code_language(true), "bash");
        assert_eq!(ed.prefs.code_language(false), "");
    });
    h.act("edit-code-language");
    h.key("cmd-a");
    h.text("invalid~~~");
    h.key("enter");
    assert!(h.apply(|ed, _, _| ed.prefs.code_language(true).is_empty()));
    h.scroll_settings(200.);
    h.click(577., 337., false);
    h.key("down");
    h.key("enter");
    h.apply(|ed, _, _| assert_eq!(ed.prefs.get("mathNumber"), "AMS"));
    h.pass("settings_default_language_rejects_fence_delimiters_and_ams_numbering_is_selectable");
}

fn reset(h: &mut Harness) {
    h.act("reset");
    h.key("enter");
    h.apply(|ed, _, _| {
        assert_eq!(ed.prefs.get("launch"), "Blank");
        assert!(ed.prefs.get("launchFolder").is_empty());
        assert_eq!(ed.prefs.scoped("pdf").get("header"), "");
        assert_eq!(ed.prefs.scoped("markdown").get("markdownEol"), "native");
        assert_eq!(ed.prefs.get("codeLang"), "");
        assert_eq!(ed.prefs.get("imageService"), "Custom");
    });
    h.pass("settings_confirm_reset_restores_global_and_per_profile_defaults");
}

fn superscript(h: &mut Harness) {
    h.act("set:pairMarkdown:true");
    h.text("次方");
    h.key("cmd-a");
    h.text("^");
    assert_eq!(h.source(), "^次方^");
    assert_eq!(h.selected(), "次方");
    h.key("cmd-z");
    assert_eq!(h.source(), "次方");
    h.pass("settings_markdown_superscript_pair_wraps_selected_text_and_undoes_once");
}
