//! Export menu entries have a stable identity, independent of order, language and label.
use crate::{menus, settings::Prefs};
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    process::Command,
};

const FIXED: usize = 4;
const EXTRA: &[(&str, &str, &str)] = &[
    ("pandoc", "Pandoc", "Pandoc"),
    ("reveal", "RevealJS", "RevealJS"),
];
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct Profile {
    pub id: String,
    pub kind: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
}

fn defaults() -> impl Iterator<Item = Profile> {
    menus::EXPORT
        .iter()
        .take_while(|e| e.id != "-")
        .filter_map(|e| e.id.strip_prefix("export-"))
        .map(|kind| Profile {
            id: kind.into(),
            kind: kind.into(),
            name: String::new(),
        })
}
pub fn templates() -> impl Iterator<Item = Profile> {
    defaults().chain(EXTRA.iter().map(|(kind, ..)| Profile {
        id: (*kind).into(),
        kind: (*kind).into(),
        name: String::new(),
    }))
}
pub fn list(p: &Prefs) -> Vec<Profile> {
    let mut profiles: Vec<_> = defaults().take(FIXED).collect();
    if let Ok(entries) = serde_json::from_str::<Vec<Profile>>(p.get("exportList")) {
        for entry in entries {
            let builtin = entry.id == entry.kind;
            let custom = entry
                .id
                .strip_prefix("user")
                .is_some_and(|s| s.parse::<u64>().is_ok());
            if (builtin || custom)
                && templates().any(|t| t.kind == entry.kind)
                && (entry.name.is_empty() || valid_name(&entry.name))
                && !profiles.iter().any(|e| e.id == entry.id)
            {
                profiles.push(entry)
            }
        }
    } else {
        profiles.extend(defaults().skip(FIXED))
    }
    profiles
}
fn valid_name(name: &str) -> bool {
    !name.trim().is_empty() && name.chars().count() <= 96 && !name.chars().any(char::is_control)
}
fn store(p: &mut Prefs, entries: &[Profile]) {
    p.set(
        "exportList",
        serde_json::to_string(&entries[FIXED..]).unwrap(),
    );
}
pub fn resolve(p: &Prefs, id: &str) -> Option<Profile> {
    list(p).into_iter().find(|e| e.id == id)
}
pub fn rename_or_add(
    p: &mut Prefs,
    id: Option<&str>,
    kind: &str,
    label: &str,
) -> Result<String, String> {
    let mut entries = list(p);
    let label = label.trim();
    if !valid_name(label)
        || entries
            .iter()
            .any(|e| Some(e.id.as_str()) != id && e.title(p).to_lowercase() == label.to_lowercase())
    {
        return Err(p
            .tr(
                "Enter a unique name with 1–96 characters.",
                "请输入不重复的名称，长度为 1 到 96 个字符。",
            )
            .into());
    }
    let entry = if let Some(id) = id {
        entries
            .iter_mut()
            .skip(FIXED)
            .find(|e| e.id == id)
            .ok_or_else(|| {
                p.tr("Cannot rename this item", "无法重命名此项")
                    .to_string()
            })?
    } else {
        let mut entry = templates()
            .find(|e| e.kind == kind)
            .ok_or_else(|| p.tr("Unknown template", "未知模板").to_string())?;
        let mut serial = p.get("exportSerial").parse::<u64>().unwrap_or(0);
        loop {
            serial = serial.wrapping_add(1);
            entry.id = format!("user{serial}");
            if !entries.iter().any(|e| e.id == entry.id) {
                break;
            }
        }
        p.set("exportSerial", serial);
        if kind == "reveal" || kind == "pandoc" {
            p.set(&format!("export.{}.outputExtension", entry.id), "html");
        }
        entries.push(entry);
        entries.last_mut().unwrap()
    };
    entry.name = label.into();
    let id = entry.id.clone();
    store(p, &entries);
    Ok(id)
}
pub fn modify(p: &mut Prefs, id: &str, op: &str) -> Option<String> {
    let mut entries = list(p);
    let idx = entries
        .iter()
        .position(|e| e.id == id)
        .filter(|&i| i >= FIXED)?;
    let mut next = id.to_owned();
    match op {
        "up" if idx > FIXED => entries.swap(idx, idx - 1),
        "down" if idx + 1 < entries.len() => entries.swap(idx, idx + 1),
        "remove" => {
            entries.remove(idx);
            p.clear_export(id);
            next = entries[idx.min(entries.len() - 1)].id.clone();
        }
        _ => return None,
    }
    store(p, &entries);
    Some(next)
}
pub fn folder(p: &Prefs, document: Option<&Path>, last: Option<&Path>) -> Option<PathBuf> {
    let current = document.and_then(Path::parent).map(Path::to_owned);
    let dir = match p.get("exportLocation") {
        "Current Folder" => None,
        "Custom" => Some(PathBuf::from(p.get("exportDirectory"))),
        _ => last.and_then(Path::parent).map(Path::to_owned),
    };
    dir.filter(|p| p.is_absolute() && p.is_dir()).or(current)
}
impl Profile {
    pub fn title<'a>(&'a self, p: &Prefs) -> &'a str {
        if !self.name.is_empty() {
            return &self.name;
        }
        if let Some(entry) = menus::EXPORT
            .iter()
            .find(|e| e.id.strip_prefix("export-") == Some(&self.kind))
        {
            return entry.title(p);
        }
        EXTRA
            .iter()
            .find(|(key, ..)| *key == self.kind)
            .map_or(&self.kind, |(_, en, zh)| p.tr(en, zh))
    }
    pub fn default_label(&self, p: &Prefs) -> String {
        let mut serial = 1;
        let entries = list(p);
        let name = self.title(p);
        let mut new = name.to_owned();
        while entries.iter().any(|e| e.title(p) == new) {
            serial += 1;
            new = format!("{name} {serial}");
        }
        new
    }
    pub fn ext<'a>(&'a self, p: &'a Prefs) -> &'a str {
        match self.kind.as_str() {
            "plain" | "html" | "reveal" => "html",
            "image" if p.get("imageFormat") == "JPEG" => "jpg",
            "image" => "png",
            "wiki" => "mediawiki",
            "markdown" => "md",
            "latexpdf" => "pdf",
            "custom" | "pandoc" => {
                let ext = p
                    .get("outputExtension")
                    .split_whitespace()
                    .next()
                    .unwrap_or("")
                    .trim_start_matches('.');
                if ext.is_empty() {
                    return "";
                }
                if !ext.is_empty()
                    && ext.len() <= 24
                    && ext
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
                {
                    ext
                } else {
                    "out"
                }
            }
            other => other,
        }
    }
    pub fn destination<'a>(&self, p: &'a Prefs) -> &'a str {
        if self.kind == "custom" {
            p.get("customDestination")
        } else {
            "File"
        }
    }
    pub fn program(
        &self,
        p: &Prefs,
        tool: &str,
        document: Option<&Path>,
        target: &Path,
    ) -> Result<Command, String> {
        let kind = self.kind.as_str();
        let vars = file_variables(document, Some(target));
        let split = |key: &str| {
            shlex::split(p.get(key)).ok_or_else(|| {
                p.tr("Invalid quotes in arguments", "命令参数引号未闭合")
                    .to_string()
            })
        };
        if kind == "custom" {
            let program = p.get("command");
            if !Path::new(program).is_absolute() {
                return Err(p
                    .tr(
                        "Set a custom export program in Preferences",
                        "请在偏好设置中填写导出程序的绝对路径",
                    )
                    .into());
            }
            let mut cmd = Command::new(program);
            let mut output = false;
            for arg in split("commandArgs")? {
                output |= arg.contains("${outputPath}");
                cmd.arg(expand(&arg, &vars));
            }
            if !output && self.destination(p) != "None" {
                cmd.arg(target);
            }
            return Ok(cmd);
        }
        let mut cmd = Command::new(tool);
        let to = match kind {
            "tex" | "latexpdf" => "latex",
            "wiki" => "mediawiki",
            "markdown" => p.get("markdownSpec"),
            "reveal" => "revealjs",
            "pandoc" => p.get("pandocTarget"),
            v => v,
        };
        if (to.is_empty() && kind != "pandoc")
            || !to
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | '+'))
        {
            return Err(p.tr("Invalid Pandoc format", "Pandoc 格式无效").into());
        }
        cmd.arg("-f").arg(Self::reader(p));
        if !to.is_empty() {
            cmd.args(["-t", to]);
        }
        if matches!(to, "rtf" | "latex" | "revealjs") || p.on("standalone") {
            cmd.arg("--standalone");
        }
        let mut file = |option: &str, key: &str| {
            if !p.get(key).is_empty() {
                cmd.args([option, p.get(key)]);
            }
        };
        match kind {
            "docx" | "odt" => file("--reference-doc", "referenceDoc"),
            "epub" => {
                file("--css", "epubCSS");
                file("--epub-cover-image", "cover");
                cmd.arg(format!(
                    "--split-level={}",
                    p.number("chapterLevel").clamp(1, 6)
                ));
            }
            "tex" | "latexpdf" | "reveal" | "pandoc" => {
                file("--template", "pandocTemplate");
                if kind == "latexpdf" {
                    file("--pdf-engine", "pdfEngine")
                }
            }
            "markdown" => {
                cmd.arg(format!("--wrap={}", p.get("markdownWrap")))
                    .arg(format!(
                        "--columns={}",
                        p.number("markdownColumns").clamp(1, 10000)
                    ))
                    .arg(format!("--eol={}", p.get("markdownEol")))
                    .arg(format!(
                        "--reference-location={}",
                        p.get("markdownLocation")
                    ));
                if p.get("markdownIndent") == "preserve" {
                    cmd.arg("--preserve-tabs");
                } else {
                    cmd.arg(format!(
                        "--tab-stop={}",
                        p.number("markdownIndent").clamp(1, 32)
                    ));
                }
                if p.on("markdownRefs") {
                    cmd.arg("--reference-links");
                }
                if p.on("markdownWebTex") {
                    cmd.arg("--math-method=webtex");
                }
                if p.on("markdownAscii") {
                    cmd.arg("--ascii");
                }
            }
            _ => (),
        }
        for arg in split("pandocExtra")? {
            let arg = expand(&arg, &vars);
            if arg.starts_with("-o") || arg.starts_with("--output") || arg == "--" {
                return Err(p
                    .tr(
                        "Choose the output file in the save dialog",
                        "请在保存对话框中选择输出文件",
                    )
                    .into());
            }
            cmd.arg(arg);
        }
        cmd.arg("-o").arg(target);
        Ok(cmd)
    }
}

pub(super) fn file_variables(
    document: Option<&Path>,
    target: Option<&Path>,
) -> std::collections::BTreeMap<String, String> {
    let input = document.unwrap_or(Path::new(""));
    let output = target.unwrap_or(Path::new(""));
    let mut values: std::collections::BTreeMap<_, _> = [
        ("outputPath", output.as_os_str()),
        ("outputFileName", output.file_stem().unwrap_or_default()),
        ("outputFileFullName", output.file_name().unwrap_or_default()),
        ("currentPath", input.as_os_str()),
        ("currentFileName", input.file_stem().unwrap_or_default()),
        (
            "currentFileNameWithoutExt",
            input.file_stem().unwrap_or_default(),
        ),
        ("currentFileFullName", input.file_name().unwrap_or_default()),
        (
            "currentFolder",
            input.parent().unwrap_or(Path::new("")).as_os_str(),
        ),
    ]
    .into_iter()
    .map(|(key, v)| (key.to_owned(), v.to_string_lossy().into_owned()))
    .collect();
    if let Some(v) = crate::mac::call("today", serde_json::json!({}))["date"].as_str() {
        values.insert("today".into(), v.into());
    }
    values
}
// Replace tokens in one pass so a file name containing a literal token stays literal.
fn expand(template: &str, vars: &std::collections::BTreeMap<String, String>) -> String {
    let mut text = template;
    let mut result = String::new();
    while let Some((head, rest)) = text.split_once("${") {
        result.push_str(head);
        if let Some((name, tail)) = rest.split_once('}')
            && let Some(value) = vars.get(name)
        {
            result.push_str(value);
            text = tail;
        } else {
            result.push_str("${");
            text = rest;
        }
    }
    result.push_str(text);
    result
}
