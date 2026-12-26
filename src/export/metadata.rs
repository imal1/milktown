use crate::settings::Prefs;
use serde_json::{Value, json};

fn scalar(raw: &str) -> String {
    crate::markdown::metadata_scalar(raw).unwrap_or_else(|| raw.trim().into())
}

fn block(lines: &mut std::iter::Peekable<std::str::Lines<'_>>, tag: &str) -> String {
    let mut text = String::new();
    let mut indent = None;
    let mut previous_plain = false;
    while let Some(&line) = lines.peek() {
        if !line.is_empty() && !line.starts_with(' ') {
            break;
        }
        let spaces = line.len() - line.trim_start_matches(' ').len();
        if !line.trim().is_empty() && spaces < *indent.get_or_insert(spaces) {
            break;
        }
        lines.next();
        let body = &line[indent.unwrap_or(spaces).min(spaces)..];
        let plain = !body.is_empty() && !body.starts_with(' ');
        if tag.starts_with('>') && previous_plain && plain {
            text.pop();
            text.push(' ');
        }
        text.push_str(body);
        text.push('\n');
        previous_plain = plain;
    }
    if !tag.ends_with('+') {
        let n = text.trim_end_matches('\n').len();
        text.truncate(n);
        if !tag.ends_with('-') && n > 0 {
            text.push('\n')
        }
    }
    text
}

#[derive(Default)]
pub(super) struct Settings {
    pub fields: serde_json::Map<String, Value>,
    pub variables: std::collections::BTreeMap<String, String>,
}
impl Settings {
    pub fn extra(&self, key: &str, default: &str) -> String {
        let base = self
            .fields
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or(default);
        self.fields
            .get(&format!("{key}-extra"))
            .and_then(Value::as_str)
            .map_or_else(|| base.to_owned(), |extra| format!("{base}\n{extra}"))
    }
}

/// Only map documented keys to export settings. Custom scalar fields are
/// isolated template values. They cannot set file paths or launch tools.
pub(super) fn read(source: &str) -> Settings {
    let mut result = Settings::default();
    let Some((data, _)) = crate::markdown::split_metadata(source) else {
        return result;
    };
    let mut lines = data.lines().peekable();
    let mut parents: Vec<(usize, String)> = Vec::new();
    while let Some(line) = lines.next() {
        let Some((key, raw)) = line.split_once(':') else {
            continue;
        };
        let indent = key.len() - key.trim_start_matches(' ').len();
        parents.retain(|(level, _)| *level < indent);
        if indent > 0 && parents.is_empty() {
            continue;
        }
        let key = key.trim();
        if key.is_empty()
            || !key
                .chars()
                .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '.'))
        {
            continue;
        }
        let raw = raw.trim();
        let path;
        let key = if let Some((_, prefix)) = parents.last() {
            path = format!("{prefix}.{key}");
            path.as_str()
        } else {
            key
        };
        if raw.is_empty()
            && lines.peek().is_some_and(|line| {
                let trimmed = line.trim_start_matches(' ');
                line.len() - trimmed.len() > indent
                    && !trimmed.starts_with("- ")
                    && trimmed.contains(':')
            })
        {
            if parents.len() < 24 {
                parents.push((indent, key.to_owned()));
            }
            continue;
        }
        let name = key.strip_prefix("typora-").unwrap_or(key);
        let tag = raw.split_whitespace().next().unwrap_or("");
        let mut values = Vec::new();
        if matches!(tag, "|" | "|+" | "|-" | ">" | ">+" | ">-") {
            values.push(block(&mut lines, tag));
        } else if raw.is_empty() {
            while let Some(item) = lines
                .peek()
                .and_then(|raw| raw.trim_start().strip_prefix("- "))
            {
                values.push(scalar(item));
                lines.next();
            }
        } else if let Some(list) = raw.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            let mut quote = None;
            let mut begin = 0;
            for (i, c) in list.char_indices() {
                match (quote, c) {
                    (Some(q), ch) if q == ch && !list[..i].ends_with('\\') => quote = None,
                    (None, '\'' | '"') if list[begin..i].trim().is_empty() => quote = Some(c),
                    (None, ',') => {
                        values.push(scalar(&list[begin..i]));
                        begin = i + 1;
                    }
                    _ => (),
                }
            }
            values.push(scalar(&list[begin..]));
        } else {
            values.push(scalar(raw));
        }
        let value = values.join(", ");
        match name {
            "keywords" | "tags" => {
                if name == "keywords" || !result.fields.contains_key("keywords") {
                    result.fields.insert("keywords".into(), json!(values));
                }
            }
            "sidebar" => match value.trim().to_ascii_lowercase().as_str() {
                "true" | "yes" | "1" => {
                    result.fields.insert(name.into(), true.into());
                }
                "false" | "no" | "0" => {
                    result.fields.insert(name.into(), false.into());
                }
                _ => (),
            },
            "title" | "author" | "subject" | "creator" | "description" | "date" | "header"
            | "footer" | "append-head" | "append-body" | "append-head-extra"
            | "append-body-extra" => {
                result.fields.insert(name.into(), value.clone().into());
            }
            _ => (),
        }
        if !matches!(
            name,
            "append-head" | "append-body" | "append-head-extra" | "append-body-extra"
        ) {
            result.variables.insert(key.into(), value);
        }
    }
    result
}
pub(super) fn paper(p: &Prefs) -> (i32, i32) {
    let mut size = match p.get("page") {
        "Letter" => (612, 792),
        "Legal" => (612, 1008),
        "A3" => (842, 1191),
        "A5" => (420, 595),
        "B5" => (499, 709),
        "Custom"
            if let Some((x, y)) = p.get("paperSize").split_once(['×', 'x', 'X', '*'])
                && let (Ok(w), Ok(h)) = (x.trim().parse::<f64>(), y.trim().parse::<f64>())
                && [w, h].into_iter().all(|v| (50.0..=1200.0).contains(&v)) =>
        {
            (
                (w * 72. / 25.4).round() as i32,
                (h * 72. / 25.4).round() as i32,
            )
        }
        _ => (595, 842),
    };
    if p.on("landscape") {
        size = (size.1, size.0)
    }
    size
}

// All consumers use points in the same order, top, bottom, left, right.
pub(super) fn margins(p: &Prefs, width: i32, height: i32) -> [f64; 4] {
    let value = |key: &str| {
        p.get(key)
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite())
            .unwrap_or(20.)
            .clamp(0., 300.)
    };
    let mm = match p.get("marginType") {
        "Narrow" => [12.7; 4],
        "Normal" => [25.4; 4],
        "Wide" => [25.4, 25.4, 50.8, 50.8],
        "Custom" => ["marginTop", "marginBottom", "marginLeft", "marginRight"].map(value),
        _ => [value("margin"); 4],
    };
    let mut pts = mm.map(|v| v * 72. / 25.4);
    for (pair, limit) in pts.chunks_mut(2).zip([height, width]) {
        let factor = ((limit as f64 - 100.) / (pair[0] + pair[1]).max(1.)).min(1.);
        pair[0] *= factor;
        pair[1] *= factor;
    }
    pts
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn export_metadata_is_data_only() {
        let md = "---\r\nfooter:\r\nauthor: ['Ye, Wen', 小满]\r\nheader: 'It''s a memo'\r\ntags:\r\n  - Book\r\n  - Paper # category\r\nfile: ~/oops\r\n  title: nested\r\n---\r\n";
        assert_eq!(
            Value::Object(read(md).fields),
            json!({"author":"Ye, Wen, 小满","footer":"","header":"It's a memo","keywords":["Book","Paper"]})
        );
        assert!(read("---\nauthor: 未闭合").fields.is_empty());
        assert_eq!(
            read("---\ntags: [ignore]\nkeywords: [one, two]\n...\n").fields["keywords"],
            json!(["one", "two"])
        );
    }
    #[test]
    fn paper_sizes() {
        let mut p = Prefs::default();
        p.set("page", "Custom");
        p.set("paperSize", "148 × 210");
        assert_eq!(paper(&p), (420, 595));
        p.set("landscape", true);
        p.set("paperSize", "50xNaN");
        assert_eq!(paper(&p), (842, 595));
    }
}
