use super::{HTML, Index, Kind, attr, decode_attr};
use std::{collections::HashMap, ops::Range};

#[derive(Default)]
pub struct Anchors(HashMap<String, usize>);
impl Anchors {
    pub fn heading(&mut self, title: &str) -> String {
        let key: String = title
            .trim()
            .to_lowercase()
            .chars()
            .filter_map(|c| {
                if c.is_whitespace() {
                    Some('-')
                } else if c.is_alphanumeric() || matches!(c, '-' | '_') {
                    Some(c)
                } else {
                    None
                }
            })
            .collect();
        let next = self.0.entry(key.clone()).or_default();
        if *next == 0 {
            *next = 1;
            return key;
        }
        let mut n = *next;
        loop {
            let candidate = format!("{key}-{n}");
            n += 1;
            if !self.0.contains_key(&candidate) {
                self.0.insert(key, n);
                self.0.insert(candidate.clone(), 1);
                return candidate;
            }
        }
    }
}
impl Index {
    pub fn anchor(&self, fragment: &str) -> Option<usize> {
        self.anchor_with(fragment, super::Features::default())
    }
    pub(crate) fn anchor_with(&self, fragment: &str, features: super::Features) -> Option<usize> {
        if fragment.is_empty() {
            return Some(0);
        }
        let query = format!("id={}", fragment.replace('&', "%26").replace('+', "%2B"));
        let decoded = url::form_urlencoded::parse(query.as_bytes())
            .next()?
            .1
            .to_lowercase();
        let mut names = Anchors::default();
        for (pos, _, text) in self.outline_with(features) {
            if names.heading(&text) == decoded || text.to_lowercase() == decoded {
                return Some(pos);
            }
        }
        let foot = format!("[{decoded}]:");
        for line in &self.lines {
            if line.kind == Kind::Reference
                && line.raw.trim_start().to_lowercase().starts_with(&foot)
            {
                return Some(line.start);
            }
            if line.kind.code() {
                continue;
            }
            for m in &line.marks {
                if m.flags & HTML != 0 && m.value.to_lowercase() == decoded {
                    return Some(line.start + m.outer.start);
                }
            }
            if matches!(
                line.kind,
                Kind::Html | Kind::HtmlStart | Kind::HtmlBody | Kind::HtmlEnd
            ) {
                for (i, _) in line.raw.match_indices('<') {
                    let tag = &line.raw[i..];
                    if let Some(end) = tag.find('>')
                        && anchor_id(&tag[..=end]).is_some_and(|s| s.to_lowercase() == decoded)
                    {
                        return Some(line.start + i);
                    }
                }
            }
        }
        None
    }
}
pub fn anchor_id(tag: &str) -> Option<String> {
    attr(tag, "id")
        .or_else(|| attr(tag, "name"))
        .map(decode_attr)
        .filter(|s| !s.is_empty())
}
pub fn emails(s: &str) -> impl Iterator<Item = Range<usize>> + '_ {
    s.match_indices('@').filter_map(move |(i, _)| {
        let user = s[..i]
            .rsplit(|ch: char| !ch.is_ascii_alphanumeric() && !"._%+-".contains(ch))
            .next()?;
        let domain = s[i + 1..]
            .split(|ch: char| !ch.is_ascii_alphanumeric() && !"-.".contains(ch))
            .next()?
            .trim_end_matches('.');
        if user.is_empty()
            || user.len() > 64
            || user.starts_with('.')
            || user.ends_with('.')
            || user.contains("..")
            || domain.len() > 253
            || !domain.contains('.')
            || domain.split('.').any(|label| {
                label.is_empty()
                    || label.len() > 63
                    || label.starts_with('-')
                    || label.ends_with('-')
            })
        {
            return None;
        }
        Some(i - user.len()..i + 1 + domain.len())
    })
}

// Return the destination in original source coordinates. For a reference image
// the path belongs to the definition, which can be far from the selected label.
impl Index {
    pub fn link_target(
        &self,
        raw: &str,
        base: usize,
        label: &str,
        url: &str,
    ) -> Option<Range<usize>> {
        use super::{punctuation, reference_key};
        let mapped = punctuation::map_rules(raw, self.strict, self.remap);
        if let Some(at) = mapped.text.rfind("](") {
            let rest = mapped.text[at + 2..].trim_start();
            let start = mapped.text.len() - rest.len();
            let len = if let Some(rest) = rest.strip_prefix('<') {
                rest.find('>')? + 2
            } else if rest.starts_with(url) {
                url.len()
            } else {
                // CommonMark decodes escaped parentheses and HTML entities in URLs.
                let mut nested = 0;
                let mut escaped = false;
                let mut n = 0;
                for (i, c) in rest.char_indices() {
                    if !escaped {
                        if c.is_whitespace() || c == ')' && nested == 0 {
                            break;
                        }
                        if c == '(' {
                            nested += 1
                        }
                        if c == ')' {
                            nested -= 1
                        }
                    }
                    n = i + c.len_utf8();
                    escaped = c == '\\' && !escaped;
                }
                n
            };
            return (len > 0)
                .then(|| base + mapped.source(start)..base + mapped.source(start + len));
        }
        let name = mapped
            .text
            .strip_suffix(']')?
            .rsplit_once("][")
            .map(|(_, id)| id)
            .filter(|id| !id.is_empty())
            .unwrap_or(label);
        let id = reference_key(name);
        if self.references.get(&id).is_none_or(|v| v != url) {
            return None;
        }
        self.lines
            .iter()
            .filter(|l| l.kind == Kind::Reference)
            .find_map(|line| {
                let m = punctuation::map_rules(&line.raw, self.strict, self.remap);
                let (key, rest) = m.text.trim_start().strip_prefix('[')?.split_once("]:")?;
                if reference_key(key) != id {
                    return None;
                }
                let rest = rest.trim_start();
                let at = m.text.len() - rest.len();
                let len = if let Some(s) = rest.strip_prefix('<') {
                    s.find('>')? + 2
                } else {
                    rest.split_whitespace().next()?.len()
                };
                Some(line.start + m.source(at)..line.start + m.source(at + len))
            })
    }
}
