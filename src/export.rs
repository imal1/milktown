mod metadata;
mod pandoc;
pub mod profiles;
use crate::markdown::{self, Features, Kind};
pub fn plain(s: &str) -> String {
    let doc = crate::document::Document::new(s);
    let mut out = String::with_capacity(s.len());
    for line in &doc.index.lines {
        if matches!(
            line.kind,
            Kind::Meta
                | Kind::Setext
                | Kind::Delimiter
                | Kind::FenceEnd
                | Kind::FenceStart(_)
                | Kind::MathStart
                | Kind::MathEnd
        ) {
            continue;
        }
        let r = line.prefix.min(line.raw.len())..line.raw.len();
        out.push_str(&markdown::project(line, None, r, Features::default()).text);
        if line.eol > 0 {
            out.push('\n')
        }
    }
    out
}

use crate::markdown::links::{Anchors, emails};
use crate::{mac, settings::Prefs, storage, theme::Theme};
use pulldown_cmark::{CodeBlockKind, CowStr, Event, Parser, Tag, TagEnd, html};
use serde_json::{Value, json};
use std::path::Path;
pub fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}
fn href(s: &str, image: bool) -> bool {
    if s.chars().any(char::is_control) {
        return false;
    }
    if let Some((scheme, _)) = s.split_once(':')
        && !scheme.contains(['#', '/', '?'])
    {
        return matches!(
            scheme.trim().to_ascii_lowercase().as_str(),
            "https" | "http" | "mailto" | "tel"
        ) || image && s.starts_with("data:image/");
    }
    true
}
fn rich_text(s: &str, p: &Prefs, links: bool) -> String {
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    let mut start = 0;
    let mut mail = emails(s).peekable();
    while i < s.len() {
        let rest = &s[i..];
        let first = rest.as_bytes()[0];
        let mut piece = None;
        while mail.peek().is_some_and(|r| r.start < i) {
            mail.next();
        }
        if links && mail.peek().is_some_and(|r| r.start == i) {
            let addr = mail.next().unwrap();
            let text = escape(&s[addr.clone()]);
            piece = Some((addr.len(), format!("<a href=\"mailto:{text}\">{text}</a>")))
        } else if first == b':'
            && p.on("emoji")
            && let Some((name, _)) = rest[1..].split_once(':')
            && let Some(g) = markdown::emoji(name)
        {
            piece = Some((name.len() + 2, g.to_owned()))
        } else if first == b'='
            && p.on("highlight")
            && let Some((text, _)) = rest.strip_prefix("==").and_then(|v| v.split_once("=="))
            && !text.is_empty()
        {
            piece = Some((text.len() + 4, format!("<mark>{}</mark>", escape(text))))
        } else if (first == b'~' && p.on("sub") || first == b'^' && p.on("sup"))
            && (i == 0 || s.as_bytes()[i - 1] != first)
            && let Some((text, tail)) = rest[1..].split_once(first as char)
            && !tail.starts_with(first as char)
            && !text.is_empty()
            && !text.contains(char::is_whitespace)
        {
            let tag = if first == b'~' { "sub" } else { "sup" };
            piece = Some((text.len() + 2, format!("<{tag}>{}</{tag}>", escape(text))))
        } else if links
            && (rest.starts_with("https://")
                || rest.starts_with("http://")
                || rest.starts_with("www."))
            && (i == 0 || !s.as_bytes()[i - 1].is_ascii_alphanumeric())
        {
            let raw = markdown::bare_url(rest);
            if raw.len() > 4 && href(raw, false) {
                let prefix = if raw.starts_with("www.") {
                    "https://"
                } else {
                    ""
                };
                let text = escape(raw);
                piece = Some((raw.len(), format!("<a href=\"{prefix}{text}\">{text}</a>")))
            }
        }
        if let Some((len, html)) = piece {
            out.push_str(&escape(&s[start..i]));
            out.push_str(&html);
            i += len;
            start = i
        } else {
            i += rest.chars().next().unwrap().len_utf8()
        }
    }
    out.push_str(&escape(&s[start..]));
    out
}
fn image_url(
    url: &str,
    path: Option<&Path>,
    root: Option<&Path>,
    p: &Prefs,
    embed: bool,
) -> String {
    if !href(url, true) {
        return String::new();
    }
    if !p.on("online") && (url.starts_with("http://") || url.starts_with("https://")) {
        return String::new();
    }
    if embed
        && let Some(file) = storage::local_path(url, path, root)
        && let Some(data) = mac::call("data-uri", json!({"path":file})).as_str()
    {
        return data.to_owned();
    }
    url.to_owned()
}
// Keep media and track links relative to the exported file, even when
// the HTML destination is a sibling of the Markdown document's folder.
fn media_target(
    src: &str,
    file: Option<&Path>,
    root: Option<&Path>,
    dest: Option<&Path>,
) -> Option<String> {
    let src = src.trim();
    if src.starts_with("//") || src.contains('\\') || src.is_empty() || !href(src, false) {
        return None;
    }
    if let Ok(url) = url::Url::parse(src) {
        return matches!(url.scheme(), "https" | "http").then(|| src.to_owned());
    }
    if let Some(base) = dest.and_then(Path::parent)
        && let Some(target) = storage::local_path(src, file, root)
        && target.is_file()
    {
        let relative = storage::relative(&target, base)
            .replace('%', "%25")
            .replace(' ', "%20")
            .replace('#', "%23")
            .replace('?', "%3F");
        let suffix = src.find(['?', '#']).map_or("", |at| &src[at..]);
        let result = format!("{relative}{suffix}");
        return (href(&result, false) && !result.contains('\\')).then_some(result);
    }
    Some(src.to_owned())
}
fn raw_html(
    raw: &str,
    file: Option<&Path>,
    root: Option<&Path>,
    p: &Prefs,
    embed: bool,
    dest: Option<&Path>,
) -> String {
    // Untrusted raw HTML enters the offscreen sanitizer as text only.
    if raw.trim().starts_with("<!--") {
        return String::new();
    }
    if let Some(clip) = crate::player::Clip::parse(raw, 0) {
        let title = escape(&clip.title);
        let link = |s: &str| media_target(s, file, root, dest);
        let Some(target) = link(&clip.url) else {
            return String::new();
        };
        let source = escape(&target);
        let permitted = |s: &str| p.on("online") || url::Url::parse(s).is_err();
        let mut attr = String::new();
        if clip.tag != "iframe" && permitted(&target) {
            attr = format!(" data-mt-media=\"{}\"", clip.tag);
            if let Some(poster) = clip
                .poster
                .as_deref()
                .and_then(link)
                .filter(|s| permitted(s))
            {
                attr.push_str(&format!(" data-mt-poster=\"{}\"", escape(&poster)))
            }
            let tracks = clip
                .tracks
                .into_iter()
                .filter_map(|mut track| {
                    track.src = link(&track.src)?;
                    permitted(&track.src).then_some(track)
                })
                .collect::<Vec<_>>();
            if !tracks.is_empty()
                && let Ok(data) = serde_json::to_string(&tracks)
            {
                attr.push_str(&format!(" data-mt-tracks=\"{}\"", escape(&data)))
            }
        }
        return format!("<a{attr} href=\"{source}\">{title}</a>\n");
    }
    let clean = raw.to_ascii_lowercase();
    if clean == "</a>" {
        return clean;
    }
    if clean.starts_with("<a ") && clean.ends_with('>') {
        let mut tag = String::from("<a");
        for key in ["name", "id", "href", "title"] {
            let Some(value) = markdown::attr(raw, key).map(markdown::decode_attr) else {
                continue;
            };
            if key == "href" && !href(&value, false) {
                continue;
            }
            tag.push_str(&format!(" {key}=\"{}\"", escape(&value)));
        }
        tag.push('>');
        return tag;
    }
    if matches!(
        clean.as_str(),
        "<u>"
            | "</u>"
            | "<br>"
            | "<br/>"
            | "<br />"
            | "<sup>"
            | "</sup>"
            | "<sub>"
            | "</sub>"
            | "<kbd>"
            | "</kbd>"
            | "<mark>"
            | "</mark>"
            | "<b>"
            | "</b>"
            | "<i>"
            | "</i>"
            | "<em>"
            | "</em>"
            | "<strong>"
            | "</strong>"
            | "<del>"
            | "</del>"
            | "<small>"
            | "</small>"
            | "<details>"
            | "</details>"
            | "<summary>"
            | "</summary>"
    ) {
        return clean;
    }
    let mut safe = String::new();
    let mut offset = 0;
    while let Some(start) = clean[offset..].find("<img").map(|n| n + offset) {
        let Some(end) = clean[start..].find('>').map(|n| start + n + 1) else {
            break;
        };
        let tag = &raw[start..end];
        if let Some(src) = markdown::attr(tag, "src") {
            let url = markdown::decode_attr(src);
            let replacement = image_url(&url, file, root, p, embed);
            let index = src.as_ptr() as usize - raw.as_ptr() as usize;
            safe.push_str(&raw[offset..index]);
            safe.push_str(&escape(&replacement));
            safe.push_str(&raw[index + src.len()..end]);
        } else {
            safe.push_str(&raw[offset..end])
        }
        offset = end
    }
    safe.push_str(&raw[offset..]);
    format!("<span data-mt=\"html\">{}</span>", escape(&safe))
}
pub fn body(s: &str, p: &Prefs, path: Option<&Path>, embed: bool) -> String {
    export_body(s, p, path, embed, None)
}
fn export_body(
    s: &str,
    p: &Prefs,
    path: Option<&Path>,
    embed: bool,
    dest: Option<&Path>,
) -> String {
    let base = storage::image_root(s.lines(), path);
    let s = markdown::split_metadata(s).map_or(s, |(_, body)| body);
    let (canonical, aliases) = markdown::math::export_latex(s, p);
    let mapped =
        markdown::punctuation::document_with_rules(&canonical, p.on("strict"), p.on("remap"));
    let features = p.features();
    let smart = markdown::punctuation::smart_export(&mapped, features.quotes, features.dashes);
    let compatible = markdown::math::legacy_export(&smart, p.on("math") && p.on("legacyMath"));
    let s = compatible.as_ref();
    let mut opts = markdown::options();
    if !p.on("alerts") {
        opts.remove(pulldown_cmark::Options::ENABLE_GFM)
    }
    if !p.on("sup") {
        opts.remove(pulldown_cmark::Options::ENABLE_SUPERSCRIPT)
    }
    if !p.on("sub") {
        opts.remove(pulldown_cmark::Options::ENABLE_SUBSCRIPT)
    }
    let root = base.as_deref();
    let math = s.contains("$$") || s.contains("math");
    let index = (math || s.contains('#') || s.contains("\n=") || s.contains("\n-")).then(|| {
        markdown::Index::with_extensions(s, p.on("strict"), p.on("remap"), p.extensions())
    });
    let equations = index
        .as_ref()
        .filter(|_| math)
        .map(|doc| {
            markdown::math::Equations::collect_export(
                doc,
                p.get("mathNumber"),
                p.on("mathLines"),
                &aliases,
            )
        })
        .unwrap_or_default();
    let code_line = std::cell::Cell::new(0);
    let toc_paragraph = std::cell::Cell::new(false);
    let heading_position = std::cell::Cell::new(0);
    let mut parser = Parser::new_ext(s, opts)
        .into_offset_iter()
        .map(|(event, range)| match event {
            Event::Start(Tag::Heading { .. }) => {
                heading_position.set(range.start);
                event
            }
            Event::Start(Tag::Paragraph) => {
                toc_paragraph.set(
                    s[range.clone()].trim().eq_ignore_ascii_case("[toc]")
                        && s[..range.start]
                            .rsplit('\n')
                            .next()
                            .unwrap_or("")
                            .trim()
                            .is_empty(),
                );
                event
            }
            Event::InlineMath(ref token) if aliases.contains_key(token.as_ref()) => {
                let n = index.as_ref().map_or(0, |doc| doc.line_at(range.start));
                Event::InlineMath(
                    equations
                        .inline(n, &aliases[token.as_ref()])
                        .into_owned()
                        .into(),
                )
            }
            Event::InlineMath(_)
                if !p.on("math")
                    || (!p.on("legacyMath")
                        && s.as_bytes().get(range.end).is_some_and(u8::is_ascii_digit)) =>
            {
                Event::Text(s[range].into())
            }
            Event::InlineMath(tex) => {
                let n = index.as_ref().map_or(0, |doc| doc.line_at(range.start));
                Event::InlineMath(equations.inline(n, &tex).into_owned().into())
            }
            Event::DisplayMath(tex) => Event::DisplayMath(
                equations
                    .block(
                        index.as_ref().map_or(0, |doc| doc.line_at(range.start)),
                        aliases.get(tex.as_ref()).map_or(&*tex, String::as_str),
                    )
                    .into_owned()
                    .into(),
            ),
            Event::Start(Tag::CodeBlock(_)) => {
                if let Some(doc) = &index {
                    code_line.set(doc.line_at(range.start))
                }
                event
            }
            _ => event,
        })
        .peekable();
    let mut events: Vec<Event<'_>> = Vec::new();
    let mut names = Anchors::default();
    let mut toc = String::new();
    let mut in_meta = false;
    let mut image = false;
    let mut in_link = false;
    while let Some(event) = parser.next() {
        if in_meta {
            if matches!(event, Event::End(TagEnd::MetadataBlock(_))) {
                in_meta = false
            }
            continue;
        }
        let result = match event {
            Event::Start(Tag::Paragraph) if toc_paragraph.get() => {
                parser
                    .by_ref()
                    .any(|ev| matches!(ev, Event::End(TagEnd::Paragraph)));
                Event::Html("<span data-mt-toc></span>".into())
            }
            Event::Start(Tag::MetadataBlock(_)) => {
                in_meta = true;
                continue;
            }
            Event::Start(Tag::BlockQuote(Some(kind))) => {
                use pulldown_cmark::BlockQuoteKind;
                let name = match kind {
                    BlockQuoteKind::Note => "NOTE",
                    BlockQuoteKind::Tip => "TIP",
                    BlockQuoteKind::Warning => "WARNING",
                    BlockQuoteKind::Caution => "CAUTION",
                    BlockQuoteKind::Important => "IMPORTANT",
                };
                let (color, _, title) = markdown::alert_style(name);
                events.push(Event::Start(Tag::BlockQuote(Some(kind))));
                Event::Html(format!("<p class=\"markdown-alert-title\" style=\"color:#{color:06x};font-weight:600\">{title}</p>\n").into())
            }
            Event::Start(Tag::Heading { level, .. }) => {
                let mut heading = String::new();
                let mut content = Vec::new();
                for ev in parser.by_ref() {
                    if matches!(ev, Event::End(TagEnd::Heading(_))) {
                        break;
                    }
                    if let Event::Text(t) | Event::Code(t) = &ev {
                        heading.push_str(t)
                    }
                    content.push(ev)
                }
                // A heading's rendered title is also its navigation identity.
                // This includes emoji and inline extensions missed by text events.
                if let Some(index) = &index
                    && let Some((_, title)) =
                        index.lines[index.line_at(heading_position.get())].heading_title(features)
                {
                    heading = title;
                }
                let key = names.heading(&heading);
                toc.push_str(&format!("<span class=\"md-toc-item md-toc-{level}\"><a class=\"md-toc-inner\" href=\"#{key}\">{}</a></span>",escape(&heading)));
                events.push(Event::Html(
                    format!("<{level} id=\"{key}\" class=\"md-heading\">").into(),
                ));
                let processed = content.into_iter().map(|ev| match ev {
                    Event::Html(x) | Event::InlineHtml(x) => {
                        Event::Html(raw_html(&x, path, root, p, embed, dest).into())
                    }
                    Event::Text(x) => Event::Html(rich_text(&x, p, false).into()),
                    Event::Start(Tag::Link { dest_url, .. }) if !href(&dest_url, false) => {
                        Event::Html("<a>".into())
                    }
                    Event::Start(Tag::Image {
                        link_type,
                        dest_url,
                        title,
                        id,
                    }) => Event::Start(Tag::Image {
                        link_type,
                        dest_url: image_url(&dest_url, path, root, p, embed).into(),
                        title,
                        id,
                    }),
                    _ => ev,
                });
                events.extend(processed);
                Event::Html(format!("</{level}>\n").into())
            }
            Event::Start(Tag::HtmlBlock) => {
                let mut block = String::new();
                for part in parser.by_ref() {
                    match part {
                        Event::Html(text) | Event::Text(text) => block.push_str(&text),
                        Event::End(TagEnd::HtmlBlock) => break,
                        _ => (),
                    }
                }
                Event::Html(raw_html(&block, path, root, p, embed, dest).into())
            }
            Event::Start(Tag::CodeBlock(lang)) => {
                let lang = match lang {
                    CodeBlockKind::Fenced(l) => {
                        l.split_whitespace().next().unwrap_or("").to_lowercase()
                    }
                    _ => String::new(),
                };
                let mut content = String::new();
                for ev in parser.by_ref() {
                    match ev {
                        Event::Text(t) => content.push_str(&t),
                        Event::End(TagEnd::CodeBlock) => break,
                        _ => (),
                    }
                }
                let diagram = match lang.as_str() {
                    "sequence" | "sequence-diagram" => "sequence",
                    "mermaid" | "zenuml" => "mermaid",
                    "flow" | "flowchart" => "flow",
                    "math" | "latex-math" if p.on("codeMath") => "math",
                    _ => "",
                };
                let body = if diagram == "math" {
                    escape(&equations.block(code_line.get(), &content))
                } else {
                    escape(&crate::markdown::diagram_source(&lang, &content))
                };
                let html = if diagram == "math" || !diagram.is_empty() && p.on("diagrams") {
                    let class = if diagram == "math" {
                        "diagram"
                    } else {
                        "diagram md-diagram-panel-preview"
                    };
                    format!("<div class=\"{class}\" data-mt=\"{diagram}\">{body}</div>\n")
                } else {
                    format!(
                        "<pre><code class=\"language-{}\">{body}</code></pre>\n",
                        escape(&lang)
                    )
                };
                Event::Html(html.into())
            }
            Event::Text(t) if !image => {
                let mut text = t.into_string();
                while let Some(Event::Text(_)) = parser.peek() {
                    if let Some(Event::Text(rest)) = parser.next() {
                        text.push_str(&rest)
                    }
                }
                if text.contains([':', '=', '^', '~', '@']) || text.contains("www.") {
                    Event::Html(rich_text(&text, p, !in_link && p.on("autoLinks")).into())
                } else {
                    Event::Text(text.into())
                }
            }
            Event::DisplayMath(tex) => Event::Html(
                format!(
                    "<span class=\"math-display\" data-mt=\"math\">{}</span>",
                    escape(&tex)
                )
                .into(),
            ),
            Event::InlineMath(tex) => Event::Html(
                format!(
                    "<span class=\"math-inline\" data-mt=\"inline\">{}</span>",
                    escape(&tex)
                )
                .into(),
            ),
            Event::Start(Tag::Image {
                link_type,
                dest_url,
                title,
                id,
            }) => {
                image = true;
                Event::Start(Tag::Image {
                    link_type,
                    dest_url: image_url(&dest_url, path, root, p, embed).into(),
                    title,
                    id,
                })
            }
            Event::End(TagEnd::Image) => {
                image = false;
                event
            }
            Event::End(TagEnd::Link) => {
                in_link = false;
                event
            }
            Event::Start(Tag::Link {
                link_type,
                dest_url,
                title,
                id,
            }) => {
                in_link = true;
                let dest_url = if href(&dest_url, false) {
                    dest_url
                } else {
                    CowStr::Borrowed("")
                };
                Event::Start(Tag::Link {
                    link_type,
                    dest_url,
                    title,
                    id,
                })
            }
            Event::SoftBreak if p.on("exportBreak") => Event::HardBreak,
            Event::InlineHtml(s)
                if ["<video", "<audio", "<iframe"]
                    .iter()
                    .any(|tag| s.to_ascii_lowercase().starts_with(tag)) =>
            {
                let tag = s[1..]
                    .split([' ', '/', '>', '\n', '\t'])
                    .next()
                    .unwrap_or("");
                let close = format!("</{tag}>");
                let mut raw = s.into_string();
                if !raw.trim_end().ends_with("/>") {
                    while let Some(part) = parser.peek() {
                        match part {
                            Event::InlineHtml(html) | Event::Text(html) => {
                                let closed = html.eq_ignore_ascii_case(&close);
                                raw.push_str(html);
                                parser.next();
                                if closed {
                                    break;
                                }
                            }
                            Event::SoftBreak | Event::HardBreak => {
                                raw.push('\n');
                                parser.next();
                            }
                            _ => break,
                        }
                    }
                }
                Event::Html(raw_html(&raw, path, root, p, embed, dest).into())
            }
            Event::Html(s) | Event::InlineHtml(s) => {
                if s.get(..3).is_some_and(|s| s.eq_ignore_ascii_case("<a ")) {
                    in_link = true
                }
                if s.eq_ignore_ascii_case("</a>") {
                    in_link = false
                }
                Event::Html(raw_html(&s, path, root, p, embed, dest).into())
            }
            v => v,
        };
        events.push(result);
    }
    let mut body = String::new();
    html::push_html(&mut body, events.into_iter());
    if !toc.is_empty() && body.contains("<span data-mt-toc></span>") {
        toc = format!("<span class=\"md-toc\"><span class=\"md-toc-content\">{toc}</span></span>");
    }
    body.replace("<span data-mt-toc></span>", &toc)
}
pub fn make_request(
    source: &str,
    p: &Prefs,
    theme: &Theme,
    path: Option<&Path>,
    dest: Option<&Path>,
    kind: &str,
    title: &str,
) -> Value {
    let selected;
    let t = if p.get("exportTheme") == "Current" {
        theme
    } else {
        let mut ep = p.clone();
        ep.set("theme", p.get("exportTheme"));
        ep.set("follow", false);
        selected = Theme::from_prefs(&ep, false);
        &selected
    };
    let embed = p.on("htmlImage") || !matches!(kind, "plain" | "html");
    let content = export_body(source, p, path, embed, dest);
    let css = if kind == "plain" {
        t.diagram_css.clone()
    } else {
        format!(
            "{} {} {}",
            t.css(),
            include_str!("../assets/export.css"),
            if p.on("firstIndent") {
                "#write > p{text-indent:2em}"
            } else {
                ""
            }
        )
    };
    let (width, height) = metadata::paper(p);
    let mut meta = if p.on("exportYaml") {
        metadata::read(source)
    } else {
        metadata::Settings::default()
    };
    for key in ["author", "subject"] {
        if !p.get(key).is_empty() && !meta.fields.contains_key(key) {
            meta.fields.insert(key.into(), p.get(key).into());
            meta.variables.insert(key.into(), p.get(key).to_owned());
        }
    }
    meta.variables.extend(profiles::file_variables(path, dest));
    let sidebar = kind == "html"
        && meta
            .fields
            .get("sidebar")
            .and_then(Value::as_bool)
            .unwrap_or_else(|| p.on("htmlSidebar"));
    let append_head = meta.extra("append-head", p.get("appendHead"));
    let append_body = meta.extra("append-body", p.get("appendBody"));
    let info = Value::Object(meta.fields);
    let filename = path
        .and_then(Path::file_name)
        .and_then(|s| s.to_str())
        .unwrap_or(title);
    let title = info["title"].as_str().unwrap_or(title);
    let margins = metadata::margins(p, width, height);
    let image = kind == "image";
    let font = if image {
        p.number("imageFont").clamp(8, 128) as f32
    } else {
        t.size
    };
    let width = match kind {
        "pdf" | "print" => width,
        "image" => p.number("imageWidth").clamp(128, 8000) as i32,
        _ => (t.width + 72.) as i32,
    };
    json!({"kind":kind,"path":dest,"physics":p.on("physics"),"content":content,"css":css,"title":title,
        "fg":format!("#{:06x}",t.fg),"bg":format!("#{:06x}",t.bg),"dark":t.dark,"size":font,
        "width":width,"height":height,"quality":p.get("imageQuality"),
        "mathHTML":p.get("mathHTML"),"codeIndent":p.code_tab_stop(),"imageFormat":p.get("imageFormat"),"header":info["header"].as_str().unwrap_or(p.get("header")),
        "footer":info["footer"].as_str().unwrap_or(p.get("footer")),
        "filename":filename,"filepath":path,"metadata":info,"pdfBreak":p.on("pdfBreak"),
        "sidebar":sidebar,"outlineLabel":p.tr("Outline","大纲"),"variables":meta.variables,
        "appendHead":append_head,"appendBody":append_body,
        "numbers":p.on("pageNumber"),"outline":p.on("pdfOutline"),
        "margins":margins,
        "online":p.on("online"),"base":path.and_then(Path::parent)})
}

pub fn figure_request(text: &str, kind: &str, t: &Theme, dest: &Path, format: &str) -> Value {
    json!({"source":text,"kind":kind,"path":dest,"width":t.width.max(720.),"size":t.size,"dark":t.dark,"css":t.css(),
        "fg":format!("#{:06x}",t.fg),"bg":format!("#{:06x}",t.bg),
        "imageFormat":match format{"svg"=>"SVG","jpg"|"jpeg"=>"JPEG",_=>"PNG"}})
}
