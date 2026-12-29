use super::{Harness, mac, notice, pick, replace};
use serde_json::json;
use std::{fs, path::Path};

pub(super) fn exercise(h: &mut Harness, root: &Path) -> anyhow::Result<()> {
    local_images(h, root)?;
    move_images(h, root)?;
    document_folders(h, root)?;
    folder_changes(h, root)?;
    external_rule(h, root)?;
    insert_paths(h, root)?;
    protected_images(h, root)?;
    image_commands(h, root)?;
    syntax(h, root)?;
    preferences(h, root)?;
    skip_directories(h, root)?;
    Ok(())
}

fn local_images(h: &mut Harness, root: &Path) -> anyhow::Result<()> {
    let input = "![甲](回声.png) ![乙](海%20风.png)\n\n<img src=\"海%20风.png\" alt=\"丙\">";
    replace(h, input);
    h.act(&format!("goto:{}", input.find("海").unwrap()));
    let renamed = root.join("海岸.png");
    let picture = root.join("海 风.png");
    pick(h, "image-rename", &[]);
    assert_eq!(h.source(), input);
    assert!(picture.is_file() && !renamed.exists());
    pick(h, "image-rename", &[&root.join("照片.txt")]);
    assert_eq!(notice(h), "Choose an image file name");
    pick(h, "image-rename", &[&picture]);
    assert_eq!(h.source(), input);
    assert!(picture.is_file() && !root.join("照片.txt").exists());
    h.pass("cancelled_or_invalid_image_rename_keeps_the_original_file_and_references");
    pick(h, "image-rename", &[&renamed]);
    assert_eq!(
        h.source(),
        "![甲](回声.png) ![乙](海岸.png)\n\n<img src=\"海岸.png\" alt=\"丙\">"
    );
    assert!(renamed.exists() && !root.join("海 风.png").exists());
    assert!(root.join("回声.png").exists());
    h.pass("rename_the_nearest_image_updates_only_its_markdown_and_html_references");
    Ok(())
}

fn move_images(h: &mut Harness, root: &Path) -> anyhow::Result<()> {
    let dest = root.join("画册");
    fs::create_dir(&dest)?;
    let original = root.join("海岸.png");
    let bytes = fs::read(&original)?;
    fs::write(dest.join("海岸.png"), b"already there")?;
    let input =
        "![照](海岸.png)\n\n![副本](海岸.png)\n\n![旧](画册/海岸.png)\n\n![遗失](未找到.png)";
    replace(h, input);
    pick(h, "move-images-all", &[&dest]);
    assert_eq!(
        h.source(),
        "![照](画册/海岸-1.png)\n\n![副本](画册/海岸-1.png)\n\n![旧](画册/海岸.png)\n\n![遗失](未找到.png)"
    );
    assert_eq!(notice(h), "Image operation failed  未找到.png");
    assert!(!original.exists());
    assert_eq!(fs::read(dest.join("海岸-1.png"))?, bytes);
    assert_eq!(fs::read(dest.join("海岸.png"))?, b"already there");
    assert_eq!(dest.read_dir()?.count(), 2);
    h.key("cmd-z");
    assert_eq!(h.source(), input);
    h.pass("move_all_images_deduplicates_avoids_overwriting_and_reports_missing_files");

    let input = "![图](回声.png)";
    replace(h, input);
    let blocked = root.join("blocked");
    fs::write(&blocked, b"occupied")?;
    for (action, target) in [
        ("image-copy", blocked.clone()),
        ("image-rename", blocked.join("新.png")),
    ] {
        h.apply(|ed, w, cx| ed.transfer_images(action, &target, w, cx));
        assert!(notice(h).starts_with("Image operation failed  "));
        assert_eq!(h.source(), input);
        assert_eq!(fs::read(root.join("回声.png"))?, bytes);
        assert_eq!(fs::read(&blocked)?, b"occupied");
    }
    h.pass("copy_or_rename_into_a_blocked_path_preserves_image_bytes_and_links");
    Ok(())
}

fn document_folders(h: &mut Harness, root: &Path) -> anyhow::Result<()> {
    let folder = root.join("upload");
    fs::create_dir(&folder)?;
    replace(h, "封面");
    pick(h, "image-copy-folder", &[&folder]);
    assert_eq!(
        h.source(),
        "---\ntypora-copy-images-to: \"./upload\"\n---\n\n封面"
    );
    h.apply(|ed, _, _| {
        assert!(ed.is_checked("image-copy-folder"));
        assert!(!ed.is_checked("image-document-upload"));
    });
    pick(h, "image-local", &[&root.join("回声.png")]);
    assert!(h.source().ends_with("封面![回声.png](upload/回声.png)"));
    assert_eq!(
        fs::read(folder.join("回声.png"))?,
        fs::read(root.join("回声.png"))?
    );
    h.pass("image_folder_named_upload_is_a_local_directory_not_an_upload_directive");
    Ok(())
}

fn folder_changes(h: &mut Harness, root: &Path) -> anyhow::Result<()> {
    let folder = root.join("upload");
    let old = h.source();
    pick(h, "image-copy-folder", &[&folder]);
    assert_eq!(h.source(), old);
    let unsupported = root.join("换\n行");
    fs::create_dir(&unsupported)?;
    pick(h, "image-copy-folder", &[&unsupported]);
    assert_eq!(notice(h), "Unsupported path");
    assert_eq!(h.source(), old);
    h.act("goto:9");
    h.act("image-document-upload");
    assert!(
        h.source()
            .starts_with("---\ntypora-copy-images-to: upload\n---")
    );
    h.apply(|ed, _, _| assert!(ed.is_checked("image-document-upload")));
    h.act("image-global");
    assert!(!h.source().contains("typora-copy-images-to"));
    h.apply(|ed, _, _| assert!(ed.is_checked("image-global")));
    h.key("cmd-z");
    h.key("cmd-z");
    assert_eq!(h.source(), old);
    h.pass("changing_a_document_copy_rule_keeps_one_yaml_key_and_undo_restores_the_old_rule");

    replace(h, "标题");
    pick(h, "image-root", &[&folder]);
    assert_eq!(h.source(), "---\ntypora-root-url: \"upload\"\n---\n\n标题");
    pick(h, "image-local", &[&folder.join("回声.png")]);
    assert!(h.source().ends_with("标题![回声.png](/回声.png)"));
    h.key("cmd-a");
    pick(h, "image-local", &[&folder.join("回声.png")]);
    assert_eq!(h.source(), "![回声.png](upload/回声.png)");
    h.pass("replacing_front_matter_drops_the_previous_image_root");

    let external = root.parent().unwrap().join("共享插图");
    let prefix = "---\ntypora-copy-images-to: ../共享插图\n---\n\n";
    replace(h, prefix);
    pick(h, "image-local", &[&root.join("回声.png")]);
    h.apply(|ed, _, _| assert_eq!(ed.active_dialog().unwrap().0, "image-request"));
    assert!(!external.exists());
    h.key("enter");
    assert_eq!(
        h.source(),
        format!("{prefix}![回声.png](../共享插图/回声.png)")
    );
    assert_eq!(
        fs::read(external.join("回声.png"))?,
        fs::read(root.join("回声.png"))?
    );
    h.pass("yaml_parent_directory_copy_requires_confirmation_then_rewrites_the_inserted_url");
    Ok(())
}

fn insert_paths(h: &mut Harness, root: &Path) -> anyhow::Result<()> {
    let picture = root.join("夕 阳.png");
    let other = root.join("回声.png");
    fs::copy(&other, &picture)?;
    h.act("set:encodeImage:false");
    h.act("set:dotSlash:true");
    h.key("cmd-a");
    h.apply(|ed, w, cx| ed.insert_images(&[root.join("手稿.md"), picture, other.clone()], w, cx));
    h.draw();
    assert_eq!(
        h.source(),
        "![夕 阳.png](<./夕 阳.png>)\n\n![回声.png](./回声.png)"
    );
    h.act("set:dotSlash:false");
    h.act("set:encodeImage:true");
    h.act("set:relative:false");
    assert_eq!(mac::call("copy-file-list", json!({"paths":[other]})), true);
    h.key("cmd-a");
    h.key("cmd-v");
    assert_eq!(h.source(), format!("![回声.png]({})", other.display()));
    h.act("set:relative:true");
    h.pass("image_path_preferences_quote_spaced_paths_and_single_file_paste_can_use_absolute_urls");

    h.act("set:images:Copy");
    h.act("set:imageFolder:blocked");
    let before = h.source();
    pick(h, "image-local", &[&other]);
    assert_eq!(h.source(), before);
    assert_eq!(fs::read(root.join("blocked"))?, b"occupied");
    h.act("copy-file-image");
    h.key("cmd-v");
    assert_eq!(notice(h), "Couldn’t paste the image");
    assert_eq!(h.source(), before);
    h.act("set:applyLocal:false");
    h.key("cmd-a");
    h.key("cmd-v");
    let path = h.source();
    let file = path.split_once("](").unwrap().1.strip_suffix(')').unwrap();
    let pasted = root.join(file).canonicalize()?;
    assert_eq!(
        pasted.parent(),
        root.parent().map(|dir| dir.join("Images")).as_deref()
    );
    assert_eq!(image::image_dimensions(&pasted)?, (24, 16));
    h.act("set:applyLocal:true");
    h.act("set:images:Keep");
    h.act("set:imageFolder:./${filename}.assets");
    h.pass(
        "blocked_image_directory_keeps_source_intact_and_disabled_rule_pastes_to_private_images",
    );
    Ok(())
}

fn protected_images(h: &mut Harness, root: &Path) -> anyhow::Result<()> {
    let broken = root.join("受损.png");
    fs::write(&broken, b"not an image")?;
    replace(h, "![插画](受损.png)");
    mac::clipboard("上一次复制", None);
    h.act("copy-file-image");
    assert_eq!(notice(h), "Could not copy this image");
    assert_eq!(mac::call("paste", json!({}))["text"], "上一次复制");
    h.pass("unreadable_image_copy_reports_failure_and_preserves_clipboard_text");
    Ok(())
}

fn image_commands(h: &mut Harness, root: &Path) -> anyhow::Result<()> {
    let picture = root.join("回声.png");
    let input = "![图](回声.png)";
    replace(h, input);
    h.act("readonly");
    h.apply(|ed, w, cx| {
        for command in [
            "image-rename",
            "image-delete",
            "image-trash",
            "image-size",
            "upload-one",
        ] {
            assert!(ed.disabled(command), "{command}");
        }
        for command in [
            "image-open",
            "image-open-file",
            "copy-file-image",
            "image-reload",
            "settings-images",
        ] {
            assert!(!ed.disabled(command), "{command}");
        }
        ed.insert_file(&picture, w, cx);
        ed.insert_images(std::slice::from_ref(&picture), w, cx);
        ed.transfer_images("image-copy", &root.join("readonly"), w, cx);
        ed.set_image_root(root);
    });
    // The isolated pasteboard also suppresses open and reveal in native/mac.m.
    assert_eq!(
        std::env::var("MILKTOWN_TEST_CLIPBOARD").as_deref(),
        Ok("isolated")
    );
    for command in [
        "image-delete",
        "image-open-file",
        "image-open",
        "image-reload",
        "copy-file-image",
    ] {
        h.act(command);
        assert_eq!(h.source(), input, "{command}");
    }
    assert_eq!(mac::call("paste", json!({}))["image"], true);
    assert!(!root.join("readonly").exists());
    h.act("readonly");
    h.pass("read_only_images_allow_copy_and_reload_but_block_rewrites_and_file_transfers");

    let temporary = root.join("临时.png");
    fs::copy(&picture, &temporary)?;
    replace(h, "![图](临时.png)");
    h.act("image-trash");
    h.apply(|ed, _, _| assert_eq!(ed.active_dialog().unwrap().0, "image-trash"));
    h.key("escape");
    assert!(temporary.exists());
    h.act("image-trash");
    fs::remove_file(&temporary)?;
    // The source disappeared while the prompt was open. Do not touch Trash.
    h.key("enter");
    assert_eq!(h.source(), "![图](临时.png)");
    h.act("copy-file-image");
    assert_eq!(notice(h), "Select a local image");
    h.act("image-open-file");
    assert_eq!(notice(h), "File not found");
    h.pass("cancelled_image_deletion_or_a_disappeared_file_leaves_the_reference_intact");

    replace(h, "![远景](http://127.0.0.1/disabled.png)");
    mac::clipboard("保留", None);
    h.act("copy-file-image");
    assert_eq!(notice(h), "Remote images disabled");
    assert_eq!(mac::call("paste", json!({}))["text"], "保留");
    h.act("image-open");
    assert_eq!(notice(h), "Cannot open this link");
    h.pass("disabled_remote_image_copy_keeps_the_existing_clipboard");

    use gpui::EntityInputHandler;
    let before = h.source();
    h.apply(|ed, w, cx| {
        ed.replace_and_mark_text_in_range(None, "zi", Some(2..2), w, cx);
        ed.command("upload-one", w, cx);
    });
    h.text("字");
    assert_eq!(h.source(), format!("{before}字"));
    assert_eq!(mac::call("paste", json!({}))["text"], "保留");
    h.pass("offline_rehosting_does_not_interrupt_input_composition_beside_the_image");
    Ok(())
}

fn syntax(h: &mut Harness, root: &Path) -> anyhow::Result<()> {
    let input = "![远景][a]\n\n[a]: 回声.png \"海 & 岸\"";
    replace(h, input);
    h.act("goto:2");
    h.act("image-html");
    assert_eq!(
        h.source(),
        "<img src=\"回声.png\" alt=\"远景\" title=\"海 &amp; 岸\" />\n\n[a]: 回声.png \"海 & 岸\""
    );
    h.key("cmd-z");
    assert_eq!(h.source(), input);
    h.pass("reference_image_html_conversion_keeps_definition_and_escapes_its_title");

    let inline = r#"前文 <img src="回声.png" alt="海"> 后文"#;
    replace(h, inline);
    h.act("goto:9");
    h.act("image-markdown");
    assert_eq!(h.source(), "前文 ![海](回声.png) 后文");
    h.key("cmd-z");
    assert_eq!(h.source(), inline);
    let ambiguous = r#"![图](回声.png "示例](<")"#;
    replace(h, ambiguous);
    h.act("image-delete");
    assert_eq!(notice(h), "No image selected");
    assert_eq!(h.source(), ambiguous);
    h.pass("inline_image_conversion_preserves_text_and_ambiguous_target_ranges_are_left_alone");

    replace(
        h,
        "<img src=\"回声.png\" style=\"color:red;width:50%;zoom:75%\" />",
    );
    h.act("image-size");
    h.key("cmd-a");
    h.text("220");
    h.key("enter");
    assert_eq!(
        h.source(),
        "<img src=\"回声.png\" style=\"color:red;width:220px;height:auto\" />"
    );
    h.pass("image_dimensions_use_pixels_and_auto_and_preserve_unrelated_style");

    for input in [
        r#"示例 `<img src="回声.png">`"#,
        r#"<img alt="空">"#,
        r#"<img src="回声.png""#,
    ] {
        replace(h, input);
        h.act("image-delete");
        assert_eq!(notice(h), "No image selected");
        h.act("image-zoom:50");
        assert_eq!(h.source(), input);
    }
    assert!(root.join("回声.png").exists());
    h.pass("inline_code_missing_source_and_incomplete_tags_are_not_image_targets");
    Ok(())
}

fn preferences(h: &mut Harness, root: &Path) -> anyhow::Result<()> {
    use crate::{Editor, Start, px, size};
    use gpui::AppContext;
    let writer = h.win;
    h.win = h.cx.open_window(size(px(720.), px(680.)), |w, app| {
        app.new(|cx| Editor::new(Start::SettingsAt(2), w, cx))
    })?;
    h.draw();
    h.act("set:locale:English");
    h.act("set:images:Copy");
    let images = root.join("设置的图像目录");
    h.act(&format!("set:imageFolder:{}", images.display()));
    assert!(!images.exists());
    assert_eq!(
        std::env::var("MILKTOWN_TEST_CLIPBOARD").as_deref(),
        Ok("isolated")
    );
    // The native clipboard isolation flag suppresses NSWorkspace launches.
    let themes = root.parent().unwrap().join("Themes");
    assert!(!themes.exists());
    h.act("open_support");
    h.act("themes");
    assert!(themes.is_dir());
    fs::remove_dir(themes)?;
    h.act("open_images");
    assert!(images.is_dir());
    h.pass("opening_the_configured_image_folder_creates_it_under_the_private_home");
    let occupied = root.join("blocked");
    h.act(&format!("set:imageFolder:{}", occupied.display()));
    h.act("open_images");
    assert_eq!(
        notice(h),
        fs::create_dir(&occupied).unwrap_err().to_string()
    );
    assert_eq!(fs::read(&occupied)?, b"occupied");
    h.act("set:imageService:uPic");
    h.act("image-pref:upic");
    h.act("image-pref:guide");
    h.apply(|ed, _, _| {
        assert_eq!(ed.prefs.image_copy_target(), occupied.to_str());
        assert_eq!(ed.prefs.get("imageService"), "uPic");
        assert!(ed.prefs.get("uploader").is_empty());
    });
    h.pass("a_blocked_image_folder_reports_an_error_and_guides_preserve_uploader_settings");
    h.apply(|_, w, _| w.remove_window());
    h.win = writer;
    h.draw();
    Ok(())
}

fn skip_directories(h: &mut Harness, root: &Path) -> anyhow::Result<()> {
    let dir = root.join("文件夹.png");
    fs::create_dir(&dir)?;
    let output = root.join("拷贝");
    fs::create_dir(&output)?;
    replace(h, "前文");
    h.act(&format!("set:imageFolder:{}", output.display()));
    h.act("set:images:Copy");
    assert_eq!(mac::call("copy-file-list", json!({"paths":[dir]})), true);
    h.key("cmd-v");
    assert_eq!(h.source(), "前文");
    assert_eq!(notice(h), fs::read(&dir).unwrap_err().to_string());
    assert_eq!(output.read_dir()?.count(), 0);
    assert!(dir.is_dir());
    h.pass("copying_a_folder_named_like_an_image_does_not_leave_a_partial_file_or_link");
    h.act("set:images:Keep");
    h.act("set:imageFolder:./${filename}.assets");
    Ok(())
}

fn external_rule(h: &mut Harness, root: &Path) -> anyhow::Result<()> {
    for input in ["题目", "---\ntitle: 题目\n---\n\n正文"] {
        replace(h, input);
        assert!(h.apply(|ed, _, _| ed.disabled("image-global")));
        h.act("image-global");
        assert_eq!(h.source(), input);
    }
    h.pass("using_global_image_defaults_preserves_unrelated_front_matter_and_plain_text");

    let folder = root.parent().unwrap().join("文稿外部");
    let fallback = root.join("全局目录");
    let rule = format!("---\ntypora-copy-images-to: {}\n---\n\n", json!(folder));
    replace(h, &rule);
    h.act("set:images:Copy");
    h.act(&format!("set:imageFolder:{}", fallback.display()));
    h.act("open_images");
    assert!(fallback.is_dir());
    assert!(!folder.exists());
    pick(h, "image-local", &[&root.join("回声.png")]);
    assert_eq!(
        h.apply(|ed, _, _| ed.active_dialog().unwrap().0.to_owned()),
        "image-request"
    );
    h.key("escape");
    assert!(!folder.exists());
    assert_eq!(h.source(), format!("{rule}![回声.png](回声.png)"));
    h.pass("absolute_yaml_folder_does_not_redirect_open_folder_or_copy_after_cancellation");

    replace(h, &rule);
    pick(h, "image-local", &[&root.join("回声.png")]);
    h.apply(|ed, _, _| {
        assert_eq!(ed.active_dialog().unwrap().0, "image-request");
        // A folder picker can complete while the copy request is on screen.
        ed.set_image_root(&root.join("upload"));
    });
    let changed = h.source();
    assert!(changed.contains("typora-root-url: \"upload\""));
    h.key("enter");
    assert!(!folder.exists());
    assert_eq!(h.source(), changed);
    h.pass("confirming_a_stale_yaml_copy_request_cannot_write_to_a_previous_destination");
    h.act("set:images:Keep");
    h.act("set:imageFolder:./${filename}.assets");
    Ok(())
}
