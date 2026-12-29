use super::{Harness, mac, notice, pick, replace, wait_for};
use serde_json::json;
use std::{fs, path::Path};

pub(super) fn exercise(h: &mut Harness, root: &Path) -> anyhow::Result<()> {
    import_html(h, root)?;
    headless_exports(h, root)?;
    paste_html(h);
    clipboard_edges(h);
    figures(h, root)?;
    exports(h, root)?;
    external_output(h, root)?;
    copy_picture(h, root)?;
    diagrams(h, root)?;
    Ok(())
}

fn import_html(parent: &mut Harness, root: &Path) -> anyhow::Result<()> {
    let mut h = Harness::new();
    h.act("set:locale:English");
    let page = root.join("图文.htm");
    let html = "<h2>插画</h2><p>正文<strong>重点</strong></p>";
    fs::write(&page, html)?;
    pick(&mut h, "import", &[&page]);
    wait_for(&mut h, "imported HTML", |h| !h.source().is_empty());
    assert_eq!(h.source(), "## 插画\n\n正文**重点**");
    assert!(h.apply(|ed, _, _| ed.doc.dirty() && ed.disabled("copy-path")));
    h.text("新");
    assert_eq!(h.source(), "## 新插画\n\n正文**重点**");
    assert_eq!(fs::read_to_string(&page)?, html);
    parent.pass("import_html_in_an_empty_window_creates_an_editable_unsaved_markdown_document");

    let invalid = root.join("invalid.html");
    fs::write(&invalid, [0xff])?;
    let before = h.source();
    pick(&mut h, "import", &[&invalid]);
    assert!(notice(&mut h).contains("UTF-8"), "{}", notice(&mut h));
    let missing = root.join("missing-converter");
    h.act(&format!("set:pandoc:{}", missing.display()));
    let document = root.join("notes.rtf");
    fs::write(&document, "notes")?;
    pick(&mut h, "import", &[&document]);
    assert!(notice(&mut h).starts_with(missing.to_str().unwrap()));
    assert_eq!(h.source(), before);
    parent.pass("unreadable_html_and_missing_converter_keep_the_unsaved_draft");

    let mut source = Harness::new();
    source.act("source");
    pick(&mut source, "import", &[&page]);
    wait_for(&mut source, "HTML in source view", |h| {
        !h.source().is_empty()
    });
    source.text("原文");
    assert_eq!(source.source(), "原文## 插画\n\n正文**重点**");
    assert_eq!(fs::read_to_string(&page)?, html);
    parent.pass("html_import_in_source_mode_starts_at_the_first_markdown_byte");
    Ok(())
}

fn paste_html(h: &mut Harness) {
    let rich = concat!(
        "<article><h3>日记</h3><aside>摘要</aside><hr>",
        "<p><i>风</i><s>霜</s><u>雨</u><code>code</code>x<sup>2</sup>y<sub>1</sub></p>",
        "<blockquote>段落</blockquote><ol start=3><li>甲</li><li>乙</li></ol>",
        "<ul><li>补记</li></ul><pre>one\ntwo</pre>",
        "<table><tr><th>名字</th></tr><tr><td>甲|乙<br>丙</td></tr></table>",
        "<unknown>文末</unknown></article>"
    );
    replace(h, "占位");
    h.key("cmd-a");
    mac::call(
        "copy",
        json!({"text":"替代文本","markdown":null,"html":rich}),
    );
    h.key("cmd-v");
    wait_for(h, "paste formatted clipboard", |h| h.source() != "占位");
    assert_eq!(
        h.source(),
        concat!(
            "### 日记\n\n摘要\n\n---\n\n*风*~~霜~~<u>雨</u>`code`x^2^y~1~\n\n",
            "> 段落\n\n3. 甲\n4. 乙\n\n- 补记\n\n```\none\ntwo\n```\n\n",
            "| 名字 |\n| --- |\n| 甲\\|乙  <br>丙 |\n\n文末"
        )
    );
    h.key("cmd-z");
    assert_eq!(h.source(), "占位");
    h.pass("rich_html_paste_converts_inline_styles_lists_quotes_code_and_table_cells_in_one_edit");
}

fn figures(h: &mut Harness, root: &Path) -> anyhow::Result<()> {
    let source = "$$\nx^2+1\n$$";
    replace(h, source);
    h.act("goto:4");
    let svg = root.join("公式.svg");
    pick(h, "figure-svg", &[]);
    assert!(!svg.exists());
    let doc = root.join("手稿.md");
    pick(h, "figure-svg", &[&doc]);
    assert_eq!(notice(h), "Choose a different output file");
    assert!(fs::read(&doc)?.is_empty());
    pick(h, "figure-svg", &[&svg]);
    wait_for(h, "saved formula", |h| {
        svg.is_file() && notice(h) == "Image saved"
    });
    let output = fs::read_to_string(&svg)?;
    assert!(output.contains("<svg") && output.contains("<path"));
    assert_eq!(h.source(), source);
    h.pass("save_equation_as_svg_does_not_change_the_original_formula");
    Ok(())
}

fn copy_picture(h: &mut Harness, root: &Path) -> anyhow::Result<()> {
    for (action, source, offset, name) in [
        (
            "copy-image",
            "# 阅读笔记\n\n求解 **公式** $x+1$。",
            0,
            "文章",
        ),
        ("math-image", "行内 $x+1$。", 9, "行内"),
        ("math-image", "$$\nx^2+1\n$$", 4, "独立"),
    ] {
        replace(h, source);
        h.act(&format!("goto:{offset}"));
        mac::clipboard("before rendering", None);
        let before = mac::call("paste", json!({}));
        assert_eq!(before["image"], false);
        assert_eq!(before["text"], "before rendering");
        h.act(action);
        wait_for(h, name, |h| {
            let after = mac::call("paste", json!({}));
            after["image"] == true
                && before["generation"] != after["generation"]
                && notice(h) == "Image copied"
        });
        let output = root.join(format!("{name}.png"));
        assert_eq!(mac::call("paste-image", json!({"path":output})), true);
        let image = image::open(output)?.into_rgba8();
        assert!(image.width() > 1 && image.height() > 1);
        assert!(
            image.pixels().any(|p| p != image.get_pixel(0, 0)),
            "{name} was blank despite the completed copy"
        );
        assert_eq!(h.source(), source);
    }
    h.pass("copy_document_and_inline_or_display_math_produce_nonblank_clipboard_images");

    replace(h, "求解 $x+1$");
    h.act("set:mathHTML:TeX");
    h.act("copy-plain-html");
    wait_for(h, "rendered TeX", |_| {
        mac::call("paste", json!({}))["html"]
            .as_str()
            .unwrap()
            .contains(r"\(x+1\)")
    });
    let board = mac::call("paste", json!({}));
    assert_eq!(board["markdown"], "求解 $x+1$");
    assert!(!board["html"].as_str().unwrap().contains("data-mt="));
    h.pass("copy_without_theme_preserves_markdown_and_renders_inline_tex_in_html");
    Ok(())
}

fn diagrams(h: &mut Harness, root: &Path) -> anyhow::Result<()> {
    let source = concat!(
        "```mermaid\nflowchart LR\n A[Alpha] --> B[Beta]\n```\n\n",
        "```sequence\nAlice->Bob: Hello\n```\n\n",
        "```flow\nst=>start: Start\ne=>end: Done\nst->e\n```\n\n",
        "正文"
    );
    replace(h, source);
    for (anchor, extension, format) in [
        ("Alpha", "png", image::ImageFormat::Png),
        ("Alice", "jpg", image::ImageFormat::Jpeg),
        ("Start", "png", image::ImageFormat::Png),
    ] {
        h.act(&format!("goto:{}", source.find(anchor).unwrap()));
        let path = root.join(format!("{anchor}.{extension}"));
        pick(h, &format!("figure-{extension}"), &[&path]);
        wait_for(h, anchor, |_| path.is_file());
        let data = fs::read(path)?;
        assert_eq!(image::guess_format(&data)?, format);
        let image = image::load_from_memory(&data)?;
        assert!(image.width() > 20 && image.height() > 20);
        assert_eq!(h.source(), source);
    }
    h.key("cmd-down");
    let none = root.join("no-figure.svg");
    h.apply(|ed, w, _| {
        assert!(ed.disabled("figure-svg"));
        ed.save_figure("svg", &none, w)
    });
    assert!(!none.exists());
    h.pass("mermaid_sequence_and_flow_diagrams_save_in_the_requested_raster_format");
    Ok(())
}

fn exports(h: &mut Harness, root: &Path) -> anyhow::Result<()> {
    let html = root.join("手稿.html");
    replace(h, "# 清晨\n\n记录 **潮汐**");
    // Isolated mode suppresses Finder and opening the exported document.
    assert_eq!(
        std::env::var("MILKTOWN_TEST_CLIPBOARD").as_deref(),
        Ok("isolated")
    );
    h.act("set:openExport:true");
    h.act("set:revealExport:true");
    pick(h, "export-html", &[&html]);
    wait_for(h, "exported HTML", |h| {
        !h.apply(|ed, _, _| ed.disabled("export-again"))
    });
    assert!(html.is_file());
    let second = root.join("手稿副本.html");
    pick(h, "export-previous", &[&second]);
    wait_for(h, "second HTML file", |h| {
        notice(h).ends_with("手稿副本.html")
    });
    assert!(fs::read_to_string(second)?.contains("<strong>潮汐</strong>"));
    let page = fs::read_to_string(html)?;
    assert!(page.contains("<strong>潮汐</strong>"));
    h.pass("export_html_through_the_save_panel_writes_formatted_content");
    Ok(())
}

fn external_output(h: &mut Harness, root: &Path) -> anyhow::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let tool = root.join("convert.sh");
    fs::write(&tool, "#!/bin/sh\nset -eu\ncat > \"$1/source.md\"\n")?;
    fs::set_permissions(&tool, fs::Permissions::from_mode(0o700))?;
    h.act(&format!("set:command:{}", tool.display()));
    h.act("set:customDestination:Folder");
    let dir = root.join("自定义导出");
    fs::create_dir(&dir)?;
    let output = dir.join("source.md");
    let source = "# 笔记\r\n两个空格  \r\n";
    replace(h, source);
    pick(h, "export-custom", &[&dir]);
    assert_eq!(fs::read_to_string(&output)?, source);
    h.key("cmd-down");
    h.text("续写");
    pick(h, "export-previous", &[]);
    assert_eq!(fs::read_to_string(&output)?, source);
    h.act("export-again");
    assert_eq!(fs::read_to_string(&output)?, format!("{source}续写"));
    h.pass("custom_export_folder_cancellation_keeps_output_and_export_again_writes_current_text");

    h.act("set:customDestination:File");
    h.act("set:outputExtension:");
    fs::write(
        &tool,
        "#!/bin/sh\ncat >/dev/null\nprintf 'failed conversion' >&2\nexit 1\n",
    )?;
    pick(h, "export-custom", &[&output]);
    assert_eq!(notice(h), "failed conversion");
    assert_eq!(fs::read_to_string(&output)?, h.source());
    h.apply(|ed, w, cx| ed.perform_export("custom", Some(dir.clone()), w, cx));
    assert_eq!(notice(h), "Select an output location");
    h.apply(|ed, w, cx| ed.perform_export("custom", Some(root.join("blocked/out")), w, cx));
    h.draw();
    assert_eq!(
        notice(h),
        fs::read(root.join("blocked/out")).unwrap_err().to_string()
    );
    assert_eq!(fs::read(root.join("blocked"))?, b"occupied");
    h.apply(|ed, w, cx| {
        milktown::export::profiles::modify(&mut ed.prefs, "custom", "remove").unwrap();
        ed.perform_export("custom", Some(output.clone()), w, cx);
    });
    assert_eq!(notice(h), "This export item was removed");
    assert_eq!(fs::read_to_string(output)?, h.source());
    h.pass("custom_export_reports_missing_profile_invalid_destination_and_failed_conversion");
    Ok(())
}

fn headless_exports(parent: &mut Harness, root: &Path) -> anyhow::Result<()> {
    let mut h = Harness::new();
    h.act("set:locale:English");
    h.text("草稿");
    h.apply(|ed, w, _| {
        assert_eq!(mac::invoke(Some(w), "window", json!({})), 0);
        assert!(ed.disabled("export-again"));
    });
    h.act("export-again");
    assert!(notice(&mut h).is_empty());
    for action in ["page-setup", "print"] {
        // native/offscreen.inc rejects a missing NSWindow before consulting a
        // print service, showing a sheet, or creating a print operation.
        h.act(action);
        wait_for(&mut h, action, |h| {
            notice(h) == "The document is not available for printing"
        });
        assert_eq!(h.source(), "草稿");
        assert!(h.apply(|ed, _, _| ed.disabled("export-again")));
    }
    parent.pass("print_and_page_setup_without_a_supported_window_report_unavailability");
    let tool = root.join("提前退出.sh");
    fs::write(&tool, "#!/bin/sh\nexit 0\n")?;
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(&tool, fs::Permissions::from_mode(0o700))?;
    // Exceed the maximum pipe capacity so the writer cannot finish even if
    // it runs before the helper process closes its stdin.
    let long = "a multiline draft that must reach the converter in full \n".repeat(4608);
    replace(&mut h, &long);
    h.act(&format!("set:command:{}", tool.display()));
    h.act("set:customDestination:None");
    h.act("export-custom");
    const EPIPE: i32 = 32;
    assert_eq!(
        notice(&mut h),
        std::io::Error::from_raw_os_error(EPIPE).to_string()
    );
    assert_eq!(h.source(), long);
    assert!(h.apply(|ed, _, _| ed.disabled("export-again")));
    parent
        .pass("converter_exiting_before_reading_the_whole_document_cannot_mark_export_successful");
    replace(&mut h, "草稿");
    h.act("set:command:/bin/cat");
    h.act("set:customDestination:Folder");
    pick(&mut h, "export-custom", &[]);
    assert_eq!(h.source(), "草稿");
    assert!(h.apply(|ed, _, _| ed.disabled("export-again")));
    h.act("set:customDestination:None");
    h.act("set:showOutput:true");
    h.apply(|ed, w, cx| {
        ed.command("export-custom", w, cx);
        milktown::export::profiles::modify(&mut ed.prefs, "custom", "remove").unwrap();
    });
    h.draw();
    h.apply(|ed, _, _| assert_eq!(ed.active_dialog().unwrap().0, "command-output"));
    h.key("enter");
    assert_eq!(mac::call("paste", json!({}))["text"], "草稿");
    assert!(h.apply(|ed, _, _| ed.disabled("export-again")));
    parent.pass("removing_a_running_export_profile_keeps_its_result_but_disables_repeat");

    let destination = root.join("未命名");
    fs::create_dir(&destination)?;
    pick(&mut h, "image-copy-folder", &[&destination]);
    assert!(
        h.source()
            .contains(&format!("typora-copy-images-to: {}", json!(destination)))
    );
    pick(&mut h, "image-local", &[&root.join("回声.png")]);
    h.apply(|ed, _, _| assert_eq!(ed.active_dialog().unwrap().0, "image-request"));
    h.key("escape");
    assert_eq!(destination.read_dir()?.count(), 0);
    parent.pass("untitled_document_records_absolute_image_folder_and_requires_confirmation");
    Ok(())
}

fn clipboard_edges(h: &mut Harness) {
    let table = "| a | b |\n|---|---|\n| 1 | 2 |";
    replace(h, table);
    h.act("goto:22");
    mac::call(
        "copy",
        json!({"text":"", "markdown":null, "html":"<b>旧内容</b>"}),
    );
    h.key("cmd-v");
    h.act("goto:26");
    mac::call(
        "copy",
        json!({"text":"", "markdown":null, "html":"<span></span>"}),
    );
    h.key("cmd-v");
    mac::call(
        "copy",
        json!({"text":"", "markdown":null, "html":"<p>甲|乙</p>"}),
    );
    h.key("cmd-v");
    wait_for(h, "escaped pipe in the final cell", |h| h.source() != table);
    assert_eq!(h.source(), "| a | b |\n|---|---|\n| 1 | 甲\\|乙2 |");
    h.key("cmd-z");
    assert_eq!(h.source(), table);
    h.pass("stale_or_empty_html_paste_does_not_interfere_with_escaping_a_table_cell");

    replace(h, "公式 $x$");
    h.act("goto:8");
    h.act("readonly");
    assert!(h.apply(|ed, _, _| ed.disabled("delete-math")));
    h.act("delete-math");
    assert_eq!(h.source(), "公式 $x$");
    h.act("readonly");
    h.act("set:math:false");
    mac::clipboard("原剪贴板", None);
    assert!(h.apply(|ed, _, _| ed.disabled("figure-svg")));
    h.act("figure-svg");
    h.act("copy-tex");
    assert_eq!(mac::call("paste", json!({}))["text"], "原剪贴板");
    h.act("set:math:true");
    h.pass("read_only_math_cannot_be_deleted_and_disabled_math_cannot_be_copied_as_tex");

    replace(h, "```rust\n```\n\n后文");
    h.act("goto:3");
    h.act("code-copy");
    assert_eq!(mac::call("paste", json!({}))["text"], "");
    h.key("cmd-down");
    assert!(h.apply(|ed, _, _| ed.disabled("code-copy")));
    h.act("code-copy");
    assert_eq!(mac::call("paste", json!({}))["text"], "");
    assert_eq!(h.source(), "```rust\n```\n\n后文");
    h.pass("empty_code_fence_copy_omits_the_fence_markers_and_the_following_paragraph");
}
