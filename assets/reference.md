# Markdown reference

Press `⌘ /` to see the source of this document. Syntax options live in **Preferences → Markdown**.

[TOC]

## Paragraphs and headings

Leave a blank line between paragraphs. Two spaces at the end of a line create a hard break. Inside a table, use `<br>`. Start a heading with one to six hash marks and a space, or underline a heading with `===` or `---` on the next line.

To include YAML metadata, start the document with a line containing `---`. End the metadata with a second separator. Use `typora-root-url` to resolve image paths beginning with a slash.

```yaml
---
title: A walk in the valley
typora-root-url: ./images
---
```

Place `[TOC]` on a line by itself for a table of contents. Use `[Back](#paragraphs-and-headings)` for an internal link.

## Inline formatting

Use `**bold**`, `*italic*`, and `~~strikethrough~~`. Surround inline code with backticks. Escape punctuation with a backslash.

- `==rain==` gives ==rain== and `<u>coast</u>` gives <u>coast</u>.
- `H~2~O` and `x^2^` give H~2~O and x^2^.
- `:sparkles:` gives :sparkles:. Type a colon and two letters for suggestions.
- Enclose a comment in `<!--` and `-->`.

## Lists and quotes

- Start a bullet with a dash, asterisk, or plus sign followed by a space.
- Start an ordered list with `1.` and a space.
- [ ] Start a task with `- [ ]` and a space.
- [x] Click the checkbox to toggle completion.

Press Return to continue a list. Return on an empty item ends the list. Use `Tab` and `⇧ Tab` to indent and outdent. A quote starts with `> `. For an alert, begin the quote with `> [!TIP]`. The other labels are NOTE, IMPORTANT, WARNING, and CAUTION.

> [!TIP]
> Select a phrase and press `⌘ B` twice to apply and remove bold.

## Links, images, and footnotes

```markdown
[Bookmark](https://example.org)
[Reading notes][notes]
[notes]: ./notes.md
![Valley](./images/valley.jpg)
<img src="valley.png" width="320" alt="Valley">
A sentence[^1]

[^1]: Footnote text
```

Hold `⌘` and click a link to open it. Press `⌃ ⌥ F` to add a footnote. Hover over a footnote to preview it. When Strict Markdown mode is off, you can also use full-width delimiters such as `【label】（url）`.

## Tables

Type `| Date | Weather |` and press Return or use `⌥ ⌘ T`. Colons in the delimiter row set the alignment.

```markdown
| Place | Weather | Temperature |
| :--- | :---: | ---: |
| Valley | Cloudy | 18 °C |
| Summit | Sunny | 12 °C |
```

Press `⌘ E` to select the current cell and `⌘ L` to select the row. Use `⇧ ↩` for a line break inside the cell and `\|` for a literal pipe.

## Code and math

Type three backticks followed by the language name and press Return. Use the field below a focused block to change its language. Press `⌥ ⌘ C` to insert a code block.

```rust
fn main() {
    println!("Hello, valley!");
}
```

Type `:smil` and press `Esc` to show emoji suggestions. Use `Tab` to accept. Within an inline formula, press `Esc` to show or hide the preview for that formula.

Enable LaTeX math delimiters under **Preferences → Markdown** to use `\( ... \)` for inline math and `\[ ... \]` for display math.

Enclose inline math in dollar signs, as in $a^2+b^2=c^2$. For display math, place `$$` on separate lines above and below the expression, or press `⌥ ⌘ B`.

$$
\int_0^1 x^n\,\mathrm{d}x=\frac{1}{n+1}
$$

## Diagrams and HTML

Use `mermaid`, `zenuml`, `sequence`, or `flow` as the language on a fenced code block. Move out of the block to see the result and click the diagram to edit its source.

```mermaid
flowchart LR
    A[Jot down an idea] --> B[Organize notes]
    B --> C[Share]
```

Static HTML is supported. The renderer excludes scripts, event handlers, and frames from document content. For offline work, use relative image paths and turn off remote images in Preferences.

## Document settings

Start a document with `---` and press Return to add YAML front matter. This example copies pictures into a folder named after the document. It also adds a PDF header, page numbers and a collapsible outline for HTML.

```yaml
---
title: Field Notes
author: Sam
typora-copy-images-to: './media/${filename}'
typora-header: '${title} · ${author}'
typora-footer: '${pageNo} / ${pageCount}'
typora-sidebar: true
---
```

Use `typora-root-url` to set the base for image paths starting with a slash. Choose Copy All Images To from Format → Image Tools to download pictures. Turning off remote images skips those links.

## Image uploads

Choose an installed uploader under Preferences → Image. Configure the destination in that app. Test Uploader asks for confirmation before sending two generated images to the selected service. A custom command takes the absolute path to the tool. Separate extra arguments with `\n`. Use `${filename}` for the document name and `${filepath}` for its full path. Milktown appends image paths to the command. The final lines of standard output must contain the corresponding URLs in order, one per line.

If the document requests `typora-copy-images-to: upload` and automatic uploads are off, you will be asked before sending an image. Cancel to keep the local image.

