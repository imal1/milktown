//! Resolve generated heading labels from a theme's computed CSS. Each view
//! has an independent counter scope, and labels never enter the document.
use crate::markdown::{Index, lists};
use serde_json::Value;
use std::sync::Arc;

#[derive(Clone, Default, Debug, PartialEq)]
pub(crate) struct Counters {
    headings: Option<Arc<Scheme>>,
    outline: Option<Arc<Scheme>>,
    toc: Option<Arc<Scheme>>,
    hidden_toc: u8,
}

#[derive(Default, Debug, PartialEq)]
struct Scheme {
    slots: usize,
    rules: [Vec<Op>; 7],
}

#[derive(Debug, PartialEq)]
enum Op {
    Set(usize, i32),
    Add(usize, i32),
    Number(usize, String),
    Literal(String),
}

pub(crate) struct Sequence<'a> {
    scheme: &'a Scheme,
    values: Vec<i32>,
}

impl Counters {
    pub(crate) fn parse(data: &Value) -> Self {
        Self {
            headings: Scheme::parse(&data["headings"]),
            outline: Scheme::parse(&data["outline"]),
            toc: Scheme::parse(&data["toc"]),
            hidden_toc: data["hiddenToc"].as_u64().unwrap_or_default() as u8,
        }
    }
    pub(crate) fn headings(&self) -> Option<Sequence<'_>> {
        self.headings.as_deref().map(Scheme::start)
    }
    pub(crate) fn outline(
        &self,
        index: &Index,
        toc: bool,
        features: crate::markdown::Features,
    ) -> Vec<(usize, u8, String)> {
        let mut rows = index.outline_with(features);
        // Hidden levels neither consume CSS counters nor provide hit areas.
        if toc && self.hidden_toc != 0 {
            rows.retain(|(_, level, _)| self.hidden_toc & (1 << level) == 0);
        }
        let scheme = if toc { &self.toc } else { &self.outline };
        if let Some(scheme) = scheme {
            let mut sequence = scheme.start();
            for (_, level, name) in &mut rows {
                name.insert_str(0, &sequence.next(*level));
            }
        }
        rows
    }
}

impl Scheme {
    fn start(&self) -> Sequence<'_> {
        let mut sequence = Sequence {
            scheme: self,
            values: vec![0; self.slots],
        };
        sequence.next(0);
        sequence
    }
    // WebKit has resolved variables and the cascade for the element and
    // ::before. Parse these declarations once, not once per line.
    fn parse(rows: &Value) -> Option<Arc<Self>> {
        let rows = rows.as_array()?;
        let mut scheme = Self::default();
        let mut names = Vec::<&str>::new();
        let mut slot = |name| {
            if let Some(id) = names.iter().position(|v| *v == name) {
                return id;
            }
            names.push(name);
            names.len() - 1
        };
        let mut generates = false;
        for (level, row) in rows.iter().take(7).enumerate() {
            let ops = &mut scheme.rules[level];
            for element in row.as_array()? {
                for kind in 0..3 {
                    let mut words = element[kind]
                        .as_str()?
                        .split_whitespace()
                        .take(128)
                        .peekable();
                    while let Some(name) = words.next() {
                        if name == "none" {
                            continue;
                        }
                        let id = slot(name);
                        let number = words.peek().and_then(|n| n.parse::<i32>().ok());
                        if number.is_some() {
                            words.next();
                        }
                        ops.push(if kind == 2 {
                            Op::Add(id, number.unwrap_or(1))
                        } else {
                            Op::Set(id, number.unwrap_or(0))
                        });
                    }
                }
                let content = element[3].as_str()?;
                if !content.contains("counter(") || content.len() > 2048 {
                    continue;
                }
                let mut rest = content.trim_start();
                let start = ops.len();
                while !rest.is_empty() && !rest.starts_with('/') {
                    if let Some((literal, tail)) = quoted(rest) {
                        ops.push(Op::Literal(literal));
                        rest = tail.trim_start();
                    } else if let Some((params, tail)) = rest
                        .strip_prefix("counter(")
                        .and_then(|s| s.split_once(')'))
                    {
                        let (name, style) = params.split_once(',').unwrap_or((params, "decimal"));
                        ops.push(Op::Number(slot(name.trim()), style.trim().to_string()));
                        rest = tail.trim_start();
                    } else {
                        // Don't expose unsupported CSS functions as text.
                        ops.truncate(start);
                        break;
                    }
                }
                generates |=
                    level > 0 && ops[start..].iter().any(|op| matches!(op, Op::Number(..)));
            }
        }
        scheme.slots = names.len();
        generates.then(|| Arc::new(scheme))
    }
}

fn quoted(input: &str) -> Option<(String, &str)> {
    let mut it = input.chars();
    let quote = it.next()?;
    if !matches!(quote, '"' | '\'') {
        return None;
    }
    let mut text = String::new();
    while let Some(ch) = it.next() {
        if ch == quote {
            return Some((text, it.as_str()));
        }
        if ch != '\\' {
            text.push(ch);
            continue;
        }
        let first = it.next()?;
        if let Some(mut code) = first.to_digit(16) {
            for _ in 1..6 {
                let Some(digit) = it.clone().next().and_then(|v| v.to_digit(16)) else {
                    break;
                };
                code = 16 * code + digit;
                it.next();
            }
            if it.as_str().starts_with(char::is_whitespace) {
                it.next();
            }
            text.push(
                char::from_u32(code)
                    .filter(|c| !c.is_control())
                    .unwrap_or(' '),
            );
        } else if !first.is_control() {
            text.push(first)
        }
    }
    None
}

impl Sequence<'_> {
    pub(crate) fn next(&mut self, level: u8) -> String {
        let mut text = String::new();
        for op in &self.scheme.rules[level as usize] {
            match op {
                Op::Set(id, n) => self.values[*id] = *n,
                Op::Add(id, n) => self.values[*id] = self.values[*id].saturating_add(*n),
                Op::Literal(s) => text.push_str(s),
                Op::Number(id, style) => {
                    let n = self.values[*id];
                    if n < 0 {
                        text.push('-');
                    }
                    let value = lists::label(style, n.unsigned_abs() as usize);
                    text.push_str(value.strip_suffix('.').unwrap_or(&value));
                }
            }
        }
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn scopes_styles_escapes_and_resets() {
        let data = json!({
            "headings":[
                [["part 2","","",""]],
                [["section 0","","part",""],["","","",r#""第 " counter(part, upper-roman) " 章\2002 ""#]],
                [["","","section 2","counter(part) '.' counter(section, decimal-leading-zero) '、'"]]
            ],
            "toc":[[],[["","chapter 5","chapter -6","counter(chapter)"]]],
            "outline":[[],[["","","", "attr(title) counter(part)"]]]
        });
        let counters = Counters::parse(&data);
        let mut s = counters.headings().unwrap();
        assert_eq!(s.next(1), "第 III 章\u{2002}");
        assert_eq!(s.next(2), "3.02、");
        assert_eq!(s.next(2), "3.04、");
        assert_eq!(s.next(1), "第 IV 章\u{2002}");
        assert_eq!(s.next(2), "4.02、");
        assert_eq!(counters.toc.unwrap().start().next(1), "-1");
        assert!(counters.outline.is_none());
    }
}
