//! Generate the operator's bilingual menu and preference index directly from the app.
use milktown2::{
    menus::{self, Entry},
    settings::{CATEGORIES, SETTINGS, THEMES},
};
use std::{collections::BTreeSet, fmt::Write};

fn write_menu(out: &mut String, items: &[Entry], path: &str, keys: &mut BTreeSet<String>) {
    for item in items.iter().filter(|e| e.id != "-") {
        let label = format!("{path}{}", item.zh);
        if let Some(children) = menus::submenu(item.id) {
            write_menu(out, children, &format!("{label} → "), keys);
            continue;
        }
        let shortcut = if item.key.is_empty() {
            "".to_owned()
        } else {
            assert!(
                keys.insert(item.key.to_owned()),
                "Duplicate shortcut {}",
                item.key
            );
            format!("`` {} ``", menus::key_label(item.key))
        };
        writeln!(
            out,
            "| {label} | {} | {shortcut} | `{}` |",
            item.en, item.id
        )
        .unwrap();
    }
}

fn main() -> anyhow::Result<()> {
    let mut out="# 菜单、快捷键与偏好设置\n\n此索引由 `cargo run --locked --example catalog` 根据应用实际注册的静态菜单和设置生成。菜单中的可用状态随选区和文档变化。最近项目、主题和系统服务会动态填充。这里的条目代表功能入口，逐场景验证情况见[功能对照](功能对照.md)。\n\n".to_string();
    let mut keys = BTreeSet::new();
    for (en, zh, items) in menus::MAIN {
        writeln!(out, "## {zh} · {en}\n")?;
        if *en == "Themes" {
            writeln!(
                out,
                "内置 {}。支持打开主题文件夹和载入用户 CSS。\n",
                THEMES.join("、")
            )?;
        } else {
            writeln!(
                out,
                "| 菜单 | English | 默认按键 | 命令 |\n| --- | --- | --- | --- |"
            )?;
            write_menu(&mut out, items, "", &mut keys);
            out.push('\n');
        }
    }
    let mut settings = BTreeSet::new();
    for (index, (en, zh, _)) in CATEGORIES.iter().enumerate() {
        writeln!(
            out,
            "## 偏好设置 → {zh} · {en}\n\n| 设置 | English | 默认值 | 键 |\n| --- | --- | --- | --- |"
        )?;
        for s in SETTINGS.iter().filter(|s| s.group == index) {
            assert!(settings.insert(s.key), "Duplicate key {}", s.key);
            let value = match s.default {
                "" if s.choices == "action" => "操作".to_string(),
                "" => "留空".to_string(),
                v => format!("`{}`", v.replace('|', "\\|")),
            };
            writeln!(out, "| {} | {} | {value} | `{}` |", s.zh, s.en, s.key)?;
        }
        out.push('\n');
    }
    let target = "docs/菜单与快捷键.md";
    if std::env::args().any(|a| a == "--check") {
        anyhow::ensure!(
            std::fs::read_to_string(target)? == out,
            "Run cargo run --locked --example catalog"
        );
    } else {
        std::fs::write(target, out)?
    }
    println!(
        "{} menu shortcuts, {} preferences and actions",
        keys.len(),
        settings.len()
    );
    Ok(())
}
