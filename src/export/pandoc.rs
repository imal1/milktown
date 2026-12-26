//! Translate extensions at Markdown source boundaries before the Pandoc
//! reader builds its AST. Custom commands always get the original document.
use super::profiles::Profile;
use crate::{
    markdown::{self, Index, Kind, links::Anchors, math::Equations},
    settings::Prefs,
};
use std::{fmt::Write, ops::Range};

impl Profile {
    pub(super) fn reader(p: &Prefs) -> String {
        // Apply smart punctuation once, according to the document preferences.
        let mut reader = String::from("markdown-smart+raw_attribute");
        for (key, feature) in [
            ("emoji", "emoji"),
            ("sup", "superscript"),
            ("sub", "subscript"),
            ("autoLinks", "autolink_bare_uris"),
        ] {
            reader.push(if p.on(key) { '+' } else { '-' });
            reader.push_str(feature);
        }
        reader
    }
    fn raw_type<'a>(&self, p: &'a Prefs) -> &'a str {
        match self.kind.as_str() {
            "wiki" => "mediawiki",
            "tex" | "latexpdf" => "latex",
            "markdown" => "markdown",
            "reveal" | "epub" => "html",
            "pandoc" => match p.get("pandocRaw") {
                "Auto" => match p.get("pandocTarget").split(['+', '-']).next().unwrap_or("") {
                    "mediawiki" => "mediawiki",
                    "latex" | "beamer" => "latex",
                    "html" | "html4" | "html5" | "revealjs" | "epub" | "epub2" | "epub3" => "html",
                    "gfm" | "commonmark" | "commonmark_x" => "markdown",
                    s if s.starts_with("markdown") => "markdown",
                    _ => "",
                },
                format => format,
            },
            _ => "",
        }
    }
    pub fn input(&self, text: String, p: &Prefs) -> String {
        if self.kind == "custom" {
            return text;
        }
        let mapped =
            markdown::punctuation::document_with_rules(&text, p.on("strict"), p.on("remap"));
        let features = p.features();
        let smart = markdown::punctuation::smart_export(&mapped, features.quotes, features.dashes);
        let s = smart.as_ref();
        let index = Index::with_extensions(s, p.on("strict"), p.on("remap"), p.extensions());
        let raw = self.raw_type(p);
        let equations = Equations::collect(&index, p.get("mathNumber"), p.on("mathLines"));
        let mut edits = Vec::<(Range<usize>, String)>::new();
        let mut toc = None;
        for (n, line) in index.lines.iter().enumerate() {
            match &line.kind {
                Kind::Toc => {
                    let value = toc.get_or_insert_with(|| contents(raw, &index, p));
                    edits.push((line.start..line.end(), value.clone()));
                    continue;
                }
                Kind::MathSingle | Kind::MathStart | Kind::FenceStart(_)
                    if matches!(line.kind, Kind::MathSingle | Kind::MathStart)
                        || (p.on("codeMath")
                            && matches!(&line.kind,Kind::FenceStart(lang) if matches!(lang.as_str(),"math"|"latex-math"))) =>
                {
                    let last = if line.kind == Kind::MathSingle {
                        n
                    } else {
                        index.group(n).end - 1
                    };
                    if last != n
                        && !matches!(index.lines[last].kind, Kind::MathEnd | Kind::FenceEnd)
                    {
                        continue;
                    }
                    let value = equations.block(n, "");
                    if !value.is_empty() {
                        edits.push((
                            line.start..index.lines[last].end(),
                            format!("\n$${value}$$\n"),
                        ))
                    }
                    continue;
                }
                Kind::Meta | Kind::Html | Kind::HtmlStart | Kind::HtmlEnd | Kind::HtmlBody => {
                    continue;
                }
                kind if kind.fenced() => continue,
                Kind::Heading(level)
                    if !p.on("strict")
                        && line.raw.starts_with('#')
                        && line
                            .raw
                            .as_bytes()
                            .get(*level as usize)
                            .is_some_and(|x| !x.is_ascii_whitespace()) =>
                {
                    let at = line.start + *level as usize;
                    edits.push((at..at, " ".into()))
                }
                _ => {}
            }
            for mark in &line.marks {
                let (outer, inner) = mark.ranges(line);
                if outer.start < line.start {
                    continue;
                }
                match mark.flags {
                    markdown::MATH if p.on("math") => {
                        let value = equations.inline(n, &mark.value);
                        edits.push((outer, format!("${value}$")))
                    }
                    markdown::MARK if p.on("highlight") && s[outer.clone()].starts_with("==") => {
                        let (open, close) = if raw == "html" {
                            ("<mark>", "</mark>")
                        } else {
                            ("[", "]{.mark}")
                        };
                        edits.push((outer.start..inner.start, open.into()));
                        edits.push((inner.end..outer.end, close.into()));
                    }
                    _ => {}
                }
            }
        }
        edits.sort_by_key(|e| e.0.start);
        let mut out = String::with_capacity(s.len());
        let mut last = 0;
        for (span, value) in edits {
            if span.start >= last {
                out.push_str(&s[last..span.start]);
                out.push_str(&value);
                last = span.end
            }
        }
        out.push_str(&s[last..]);
        out
    }
}

fn raw_block(format: &str, source: &str) -> String {
    format!("\n```{{={format}}}\n{source}\n```\n")
}
fn contents(raw: &str, index: &Index, p: &Prefs) -> String {
    match raw {
        "mediawiki" => return raw_block("mediawiki", "__TOC__"),
        "latex" => return raw_block("latex", r"\tableofcontents"),
        "markdown" => return raw_block("markdown", "[toc]"),
        "none" => return String::new(),
        _ => (),
    }
    let html = raw == "html";
    let mut body = if html {
        "<nav class=\"md-toc\">".to_string()
    } else {
        "\n".to_string()
    };
    let mut names = Anchors::default();
    let mut levels = Vec::new();
    for (_, level, label) in index.outline_with(p.features()) {
        let trimmed = label.trim_start_matches(|c: char| !c.is_alphabetic());
        let id = names.heading(if trimmed.is_empty() {
            "section"
        } else {
            trimmed
        });
        while levels.last().is_some_and(|v| *v >= level) {
            levels.pop();
        }
        let depth = levels.len();
        levels.push(level);
        if html {
            let _ = write!(
                body,
                "<div class=\"md-toc-h{level}\"><a href=\"#{id}\">{}</a></div>",
                super::escape(&label)
            );
        } else {
            let safe = label
                .replace('\\', "\\\\")
                .replace('[', "\\[")
                .replace(']', "\\]");
            let _ = writeln!(body, "{}- [{safe}](#{id})", "    ".repeat(depth));
        }
    }
    if html {
        body.push_str("</nav>");
        raw_block("html", &body)
    } else {
        body
    }
}
