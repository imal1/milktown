use super::{Registered, Theme, font_value};
use crate::{
    mac,
    storage::{self, Stamp},
};
use serde_json::json;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

#[derive(Default, Debug, Clone, PartialEq)]
pub(super) struct LocalFiles {
    files: BTreeMap<PathBuf, Option<Stamp>>,
    fonts: BTreeMap<String, String>,
    font_bytes: u64,
}

fn local_path(base: &Path, url: &str) -> Option<PathBuf> {
    let reference = url.trim().trim_matches(['\'', '"']);
    if reference.starts_with('/') || reference.contains(':') {
        return None;
    }
    url::Url::from_directory_path(base)
        .ok()?
        .join(reference)
        .ok()?
        .to_file_path()
        .ok()
}

impl LocalFiles {
    pub fn watch(&mut self, path: &Path) {
        self.files.insert(path.to_owned(), storage::stamp(path));
    }
    fn font_url(&mut self, root: &Path, alias: &str, path: &Path) -> Option<String> {
        let path = path.canonicalize().ok()?;
        if !path.starts_with(root) || self.files.len() > 80 {
            return None;
        }
        let mime = match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
            "woff2" => "woff2",
            "woff" => "woff",
            "ttf" => "ttf",
            "otf" => "otf",
            _ => return None,
        };
        let size = path.metadata().ok()?.len();
        if size == 0 || size > 32_000_000 || size + self.font_bytes > 48_000_000 || !path.is_file()
        {
            return None;
        }
        let info = mac::call("font-info", json!({"path":path}));
        let family = info["family"].as_str()?;
        let data = info["base64"].as_str()?;
        self.fonts.insert(alias.to_lowercase(), family.to_string());
        self.font_bytes += size;
        self.watch(&path);
        Some(format!("url(data:font/{mime};base64,{data})"))
    }

    // Resolve each URL relative to the file that declared it, before @imports
    // are flattened. Only validated font files inside Themes can be embedded.
    pub fn embed_fonts(&mut self, root: &Path, base: &Path, css: &str) -> String {
        let mut rest = css;
        let mut output = String::new();
        while let Some((before, section)) = rest.split_once("@font-face") {
            output.push_str(before);
            output.push_str("@font-face");
            let Some((face, after)) = section.split_once('}') else {
                output.push_str(section);
                return output;
            };
            let family = face
                .split_once('{')
                .and_then(|(_, decl)| {
                    decl.split(';').find_map(|s| {
                        let (k, v) = s.split_once(':')?;
                        k.trim()
                            .eq_ignore_ascii_case("font-family")
                            .then(|| font_value(v))
                    })
                })
                .unwrap_or_default();
            let mut text = face;
            while let Some((prefix, tail)) = text.split_once("url(") {
                let Some((url, remainder)) = tail.split_once(')') else {
                    break;
                };
                output.push_str(prefix);
                if let Some(path) = local_path(base, url)
                    && let Some(data) = self.font_url(root, &family, &path)
                {
                    output.push_str(&data);
                } else if url
                    .trim_start_matches(['\'', '"', ' '])
                    .starts_with("data:font/")
                {
                    output.push_str("url(");
                    output.push_str(url);
                    output.push(')');
                } else {
                    output.push_str("local('')")
                }
                text = remainder;
            }
            output.push_str(text);
            output.push('}');
            rest = after;
        }
        output.push_str(rest);
        output
    }

    pub fn alias(&self, name: String) -> String {
        self.fonts
            .get(&name.to_lowercase())
            .cloned()
            .unwrap_or(name)
    }
}

impl Theme {
    pub(crate) fn files_changed(&self) -> bool {
        self.local
            .files
            .iter()
            .any(|(file, stamp)| &storage::stamp(file) != stamp)
    }
    pub(crate) fn register_faces(&self, cx: &mut gpui::App) {
        if self.local.fonts.is_empty() {
            return;
        }
        for (file, stamp) in &self.local.files {
            if !file.extension().is_some_and(|ext| {
                matches!(
                    ext.to_ascii_lowercase().to_str(),
                    Some("ttf" | "otf" | "woff2" | "woff")
                )
            }) {
                continue;
            }
            if cx.global::<Registered>().0.get(file) == Some(stamp) {
                continue;
            }
            let Ok(bytes) = fs::read(file) else { continue };
            match cx
                .text_system()
                .add_fonts(vec![std::borrow::Cow::Owned(bytes)])
            {
                Ok(()) => {
                    cx.global_mut::<Registered>()
                        .0
                        .insert(file.clone(), stamp.clone());
                }
                Err(err) => eprintln!("Cannot load theme font {}: {err}", file.display()),
            }
        }
    }
}
