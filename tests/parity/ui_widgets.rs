use super::{pointer::hover, *};

fn filter(h: &mut Harness, text: &str) {
    h.click(68., 50., false);
    h.key("cmd-a");
    h.text(text);
}

pub(super) fn exercise(h: &mut Harness) -> anyhow::Result<()> {
    let writer = h.win;
    h.win = h.cx.open_window(size(px(720.), px(480.)), |w, app| {
        app.new(|cx| Editor::new(Start::SettingsAt(0), w, cx))
    })?;
    h.draw();
    h.act("set:locale:English");
    filter(h, "unmatched-setting-name");
    h.click(610., 55., false);
    assert!(h.apply(|ed, _, _| ed.active_dialog().is_none()));
    filter(h, "header");
    h.key("tab");
    h.key("shift-tab");
    h.key("up");
    h.key("cmd-b");
    h.key("cmd-/");
    assert!(h.apply(|ed, _, _| ed.disabled("source") && !ed.is_checked("source")));
    assert!(h.source().is_empty());
    hover(h, (610., 55.));
    h.click(610., 55., false);
    h.apply(|ed, _, _| assert_eq!(ed.active_dialog().map(|d| d.0), Some("set:header")));
    h.text("Draft ${pageNo}");
    h.key("enter");
    h.apply(|ed, _, _| assert_eq!(ed.prefs.get("header"), "Draft ${pageNo}"));
    h.pass("preference_search_after_an_empty_result_edits_the_pdf_header_template");

    filter(h, "appendBody");
    h.click(610., 55., false);
    h.apply(|ed, _, _| assert_eq!(ed.active_dialog().map(|d| d.0), Some("set:appendBody")));
    h.text("<p>${title}</p>");
    h.key("enter");
    h.apply(|ed, _, _| {
        assert_eq!(ed.prefs.get("appendBody"), "<p>${title}</p>");
        assert_eq!(ed.prefs.get("header"), "Draft ${pageNo}");
    });
    h.pass("preference_search_keeps_html_additions_separate_from_print_headers");

    filter(h, "speed");
    let speed = h.apply(|ed, _, _| ed.prefs.get("speed").to_owned());
    for value in ["not a number", "418"] {
        h.click(640., 54., false);
        h.apply(|ed, _, _| assert_eq!(ed.active_dialog().map(|d| d.0), Some("set:speed")));
        h.key("cmd-a");
        h.text(value);
        h.key("enter");
        if value == "418" {
            h.apply(|ed, _, _| assert_eq!(ed.prefs.get("speed"), "418"));
        } else {
            h.apply(|ed, _, _| {
                assert_eq!(ed.visible_notice(), Some("Enter a number"));
                assert_eq!(ed.prefs.get("speed"), speed);
            });
        }
    }
    h.pass("preference_search_rejects_invalid_reading_speed_before_accepting_a_number");

    h.act("set:treeFiles:Custom");
    filter(h, "treeFiles");
    h.click(610., 55., false);
    h.apply(|ed, _, _| assert_eq!(ed.active_dialog().map(|d| d.0), Some("set:filter")));
    h.key("cmd-a");
    h.text("*.md,!secret*");
    h.key("enter");
    h.apply(|ed, _, _| assert_eq!(ed.prefs.get("filter"), "*.md,!secret*"));
    h.pass("custom_tree_filter_opens_from_the_search_result_and_keeps_exclusions");

    filter(h, "Light theme");
    h.click(630., 55., false);
    h.key("down");
    h.key("enter");
    h.apply(|ed, _, _| assert_ne!(ed.prefs.get("theme"), "GitHub"));
    filter(h, "Reset preferences");
    hover(h, (269., 55.));
    h.click(269., 55., false);
    h.apply(|ed, _, _| assert_eq!(ed.active_dialog().map(|d| d.0), Some("reset")));
    h.key("escape");
    h.apply(|ed, _, _| {
        assert_ne!(ed.prefs.get("theme"), "GitHub");
        assert_eq!(ed.prefs.get("speed"), "418");
    });
    h.pass("preference_search_allows_theme_choice_and_canceling_reset_keeps_the_selection");

    // Broad queries span multiple settings sections. Escape clears the
    // scrolled results and leaves the search box ready for the next query.
    for query in ["e", "a", "i"] {
        filter(h, query);
        h.scroll_settings(450.);
        h.key("escape");
        h.text("speed");
        h.click(642., 56., false);
        h.apply(|ed, _, _| assert_eq!(ed.active_dialog().map(|d| d.0), Some("set:speed")));
        h.key("escape");
    }
    h.pass("escape_clears_a_scrolled_preferences_search_and_returns_to_the_first_row");

    h.apply(|_, w, _| w.remove_window());
    scroll_list(h)?;
    h.win = writer;
    h.draw();
    Ok(())
}

fn scroll_list(h: &mut Harness) -> anyhow::Result<()> {
    use milktown::export::profiles;
    h.win = h.cx.open_window(size(px(720.), px(280.)), |w, app| {
        app.new(|cx| Editor::new(Start::SettingsAt(4), w, cx))
    })?;
    h.draw();
    let profiles = h.apply(|ed, _, _| profiles::list(&ed.prefs));
    let last = h.apply(|ed, _, _| profiles.last().unwrap().title(&ed.prefs).to_owned());
    pointer::wheel(h, 248., 126., -1000.);
    h.click(244., 227., false);
    h.act("preset:rename");
    h.apply(|ed, _, _| assert_eq!(ed.active_dialog().map(|d| d.0), Some("preset-rename")));
    h.key("cmd-a");
    h.key("cmd-c");
    assert_eq!(copied(), last);
    h.key("escape");
    pointer::wheel(h, 248., 126., 1000.);
    h.click(244., 42., false);
    h.act("preset:rename");
    h.apply(|ed, _, _| {
        assert!(ed.active_dialog().is_none());
        assert_eq!(profiles::list(&ed.prefs), profiles);
    });
    h.apply(|_, w, _| w.remove_window());
    h.pass("scrolling_a_compact_preferences_list_reaches_its_last_item_then_returns_to_general");
    Ok(())
}
