//! Image transfers use only the harness's private clipboard and temporary files.
use super::{Harness, files_picker::pick, mac};
use serde_json::json;
use std::{fs, path::Path};

#[path = "transfer_images.rs"]
mod images;
#[path = "transfer_output.rs"]
mod output;
#[path = "transfer_system.rs"]
mod system;
#[path = "transfer_upload.rs"]
mod upload;

pub(super) fn exercise(parent: &mut Harness, home: &Path) -> anyhow::Result<()> {
    let root = home.canonicalize()?.join("图片传输");
    fs::create_dir(&root)?;
    let mut h = Harness::new();
    h.act("set:locale:English");
    h.act("set:autoSave:false");
    let doc = root.join("手稿.md");
    fs::write(&doc, "")?;
    pick(&mut h, "open", &[&doc]);
    paste_files(&mut h, &root)?;
    copy_formats(&mut h);
    paste_link(&mut h);
    selection_clipboard(&mut h);
    images::exercise(&mut h, &root)?;
    system::exercise(&mut h, &root)?;
    upload::exercise(&mut h, &root)?;
    output::exercise(&mut h, &root)?;
    parent.checks.extend(h.checks);
    Ok(())
}

fn paste_files(h: &mut Harness, root: &Path) -> anyhow::Result<()> {
    let first = root.join("海 风.png");
    let second = root.join("回声.png");
    image::RgbaImage::from_pixel(24, 16, image::Rgba([33, 67, 111, 255])).save(&first)?;
    fs::copy(&first, &second)?;
    assert_eq!(
        mac::call("copy-file-list", json!({"paths":[first, second]})),
        true
    );
    h.key("cmd-v");
    assert_eq!(
        h.source(),
        "![海 风.png](海%20风.png)\n\n![回声.png](回声.png)"
    );
    h.key("cmd-z");
    assert_eq!(h.source(), "");
    h.pass("paste_multiple_image_urls_preserves_order_and_undoes_in_one_edit");

    let notes = root.join("文摘.md");
    fs::write(&notes, "摘录")?;
    assert_eq!(
        mac::call("copy-file-list", json!({"paths":[notes, second]})),
        true
    );
    h.key("cmd-v");
    assert_eq!(h.source(), "[文摘.md](文摘.md)");
    h.key("cmd-z");
    assert_eq!(h.source(), "");
    assert_eq!(fs::read_to_string(&notes)?, "摘录");
    h.pass("mixed_clipboard_files_insert_the_primary_document_link_without_an_image_batch");
    Ok(())
}

fn copy_formats(h: &mut Harness) {
    let table = "| 甲 | 乙 |\r\n|---|---|\r\n| 1 | 2 |";
    let body = format!("开头\r\n\r\n{table}\r\n\r\n末尾");
    h.text(&body);
    h.act("goto:12");
    h.act("copy-table");
    assert_eq!(mac::call("paste", json!({}))["text"], table);
    assert_eq!(h.source(), body);
    h.pass("copy_table_keeps_raw_pipes_and_crlf_without_surrounding_paragraphs");
}

fn replace(h: &mut Harness, text: &str) {
    h.key("cmd-a");
    h.text(text);
    assert_eq!(h.source(), text);
}

fn paste_link(h: &mut Harness) {
    replace(h, "清晨 **薄雾**");
    h.act("copy-text");
    let board = mac::call("paste", json!({}));
    assert_eq!(board["text"], "清晨 薄雾");
    assert_eq!(board["html"], "");
    h.act("copy-html");
    let board = mac::call("paste", json!({}));
    assert_eq!(board["text"], "<p>清晨 <strong>薄雾</strong></p>\n");
    assert_eq!(board["markdown"], board["text"]);
    assert_eq!(board["html"], "");
    h.pass("copy_plain_text_and_html_code_include_the_whole_unselected_document");

    replace(h, "说明");
    h.key("cmd-a");
    mac::clipboard("http://127.0.0.1/notes", None);
    h.key("cmd-v");
    assert_eq!(h.source(), "[说明](http://127.0.0.1/notes)");
    h.key("cmd-z");
    assert_eq!(h.selected(), "说明");
    mac::clipboard("http://127.0.0.1/notes 后记", None);
    h.key("cmd-v");
    assert_eq!(h.source(), "http://127.0.0.1/notes 后记");
    h.pass("paste_only_a_single_url_wraps_the_selection_as_a_link");

    replace(h, "前一行\r\n");
    h.act("set:copyLine:true");
    h.key("cmd-x");
    assert_eq!(mac::call("paste", json!({}))["markdown"], "\r\n");
    assert_eq!(h.source(), "前一行");
    h.key("cmd-z");
    assert_eq!(h.source(), "前一行\r\n");
    h.pass("cut_empty_last_line_copies_exactly_the_final_crlf_and_undo_restores_it");
}

fn notice(h: &mut Harness) -> String {
    h.apply(|ed, _, _| ed.visible_notice().unwrap_or_default().to_owned())
}

fn wait_for(h: &mut Harness, outcome: &str, mut ready: impl FnMut(&mut Harness) -> bool) {
    use std::time::{Duration, Instant};
    let until = Instant::now() + Duration::from_secs(10);
    while !ready(h) {
        assert!(
            Instant::now() < until,
            "waiting for {outcome}, last notice was {}",
            notice(h)
        );
        mac::call("pump", json!({"seconds":0.01}));
        h.apply(|ed, w, cx| ed.tick(w, cx));
        h.draw();
    }
}

fn selection_clipboard(h: &mut Harness) {
    let draft = "![示例](回声.png)\n\n后文";
    replace(h, draft);
    h.act("goto:5");
    h.act("select-line");
    assert_eq!(h.selected(), "![示例](回声.png)");
    mac::call("copy", json!({"text":"纯文本","markdown":"**强调**"}));
    h.key("cmd-v");
    assert_eq!(h.source(), "**强调**\n\n后文");
    h.key("cmd-z");
    h.act("paste-plain");
    assert_eq!(h.source(), "纯文本\n\n后文");
    h.key("cmd-z");
    assert_eq!(h.source(), draft);
    h.pass("normal_and_plain_paste_over_a_complete_image_line_keep_the_next_paragraph");

    let body = "前 ![插画](回声.png) 后";
    replace(h, body);
    let caret = h.apply(|ed, _, _| ed.page.caret(6));
    h.click_button(
        caret.x + 0.5,
        caret.y + 40.,
        false,
        gpui::MouseButton::Right,
    );
    h.key("escape");
    h.act("copy-file-image");
    assert_eq!(mac::call("paste", json!({}))["image"], true);
    assert_eq!(h.source(), body);
    h.pass("inline_image_context_keeps_the_surrounding_text_and_copies_the_file");

    h.key("cmd-f");
    h.key("cmd-a");
    h.text("查询");
    mac::clipboard("保留", None);
    h.act("copy");
    assert_eq!(mac::call("paste", json!({}))["text"], "保留");
    h.click_button(200., 44., false, gpui::MouseButton::Right);
    h.key("escape");
    h.key("cmd-a");
    h.key("cmd-c");
    assert_eq!(mac::call("paste", json!({}))["text"], "查询");
    h.key("escape");
    assert_eq!(h.source(), body);
    h.pass("find_field_copies_its_selection_without_touching_the_document");

    let table = "| a | b |\n|---|---|\n| 1 | 2 |";
    replace(h, table);
    h.act("select-line");
    h.key("cmd-x");
    assert_eq!(h.source(), "| a | b |\n|---|---|\n|  |  |");
    h.key("cmd-z");
    assert_eq!(h.source(), table);
    h.act("select-line");
    mac::clipboard("新", None);
    h.key("cmd-v");
    assert_eq!(h.source(), "| a | b |\n|---|---|\n| 新 |  |");
    mac::clipboard("", None);
    h.key("cmd-v");
    h.key("cmd-z");
    assert_eq!(h.source(), table);
    h.pass("cut_and_paste_table_cells_preserve_the_grid_and_empty_clipboard_is_a_no_op");
}
