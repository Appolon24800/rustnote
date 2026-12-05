//! Converts server HTML fragments into native text blocks.

use scraper::{ElementRef, Html};
use serde::{Deserialize, Serialize};
use url::Url;

/// A document that can be displayed without an HTML renderer.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct RichText {
    /// Top-level blocks in display order.
    pub blocks: Vec<Block>,
}

/// A portion of text with uniform formatting, or an inline image.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Inline {
    /// Text or an image's alternative text.
    pub text: String,
    /// Formatting inherited from enclosing elements.
    pub style: Style,
    /// Link destination, if present.
    pub link: Option<String>,
    /// Image source, if present.
    pub image: Option<String>,
}

/// Formatting that a native renderer can apply to a text run.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Style {
    /// Use a bold weight.
    pub bold: bool,
    /// Use an italic face.
    pub italic: bool,
    /// Underline the text.
    pub underline: bool,
    /// Draw a line through the text.
    pub strikethrough: bool,
    /// HTML or CSS text colour.
    pub colour: Option<String>,
}

/// One cell in a table.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Cell {
    /// Whether this cell is a header.
    pub header: bool,
    /// Number of columns the cell spans.
    pub columns: u32,
    /// Number of rows the cell spans.
    pub rows: u32,
    /// Cell content.
    pub blocks: Vec<Block>,
}

/// A block in a native text document.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Block {
    /// A run of inline content.
    Paragraph(Vec<Inline>),
    /// A heading and its level from 1 to 6.
    Heading(u8, Vec<Inline>),
    /// Each item contains its own blocks so lists can nest.
    List {
        /// Initial number for an ordered list. Unordered lists use none.
        start: Option<i64>,
        /// Item blocks in display order.
        items: Vec<Vec<Block>>,
    },
    /// A quoted section.
    Quote(Vec<Block>),
    /// A table in row order.
    Table(Vec<Vec<Cell>>),
    /// Preformatted text with its original spacing.
    Preformatted(String),
    /// A horizontal rule.
    Rule,
}

impl RichText {
    /// Parses an HTML fragment with HTML5 tag and entity handling.
    pub fn from_html(fragment: &str) -> Self {
        let html = Html::parse_fragment(fragment);
        Self {
            blocks: blocks(html.root_element(), &Inline::default(), 0),
        }
    }

    /// Preserves plaintext, including line breaks and literal angle brackets.
    pub fn from_plain(text: &str) -> Self {
        if text.is_empty() {
            return Self::default();
        }
        Self {
            blocks: vec![Block::Paragraph(vec![Inline {
                text: text.into(),
                ..Inline::default()
            }])],
        }
    }

    /// Renders the document as plain text with line breaks between blocks.
    pub fn plain_text(&self) -> String {
        plain_blocks(&self.blocks)
    }

    /// Resolves relative links against a trusted document URL and allows only
    /// same-origin network images for authenticated fetching.
    pub fn resolve_urls(&mut self, base: &Url) {
        fn walk(blocks: &mut [Block], base: &Url) {
            for block in blocks {
                match block {
                    Block::Paragraph(runs) | Block::Heading(_, runs) => {
                        for run in runs {
                            run.link = run.link.take().and_then(|link| {
                                base.join(&link)
                                    .ok()
                                    .filter(|url| safe_url(url.as_str(), false).is_some())
                                    .map(|url| url.to_string())
                            });
                            run.image = run.image.take().and_then(|image| {
                                base.join(&image)
                                    .ok()
                                    .filter(|url| {
                                        safe_url(url.as_str(), true).is_some()
                                            && (url.scheme() == "data"
                                                || url.origin() == base.origin())
                                    })
                                    .map(|url| url.to_string())
                            });
                        }
                    }
                    Block::List { items, .. } => {
                        for item in items {
                            walk(item, base);
                        }
                    }
                    Block::Quote(children) => walk(children, base),
                    Block::Table(rows) => {
                        for cell in rows.iter_mut().flatten() {
                            walk(&mut cell.blocks, base);
                        }
                    }
                    Block::Preformatted(_) | Block::Rule => {}
                }
            }
        }
        walk(&mut self.blocks, base);
    }
}

fn plain_blocks(blocks: &[Block]) -> String {
    blocks
        .iter()
        .map(|block| match block {
            Block::Paragraph(runs) | Block::Heading(_, runs) => runs
                .iter()
                .map(|run| run.text.as_str())
                .collect::<String>()
                .trim()
                .to_owned(),
            Block::List { start, items } => items
                .iter()
                .enumerate()
                .map(|(index, item)| {
                    let marker = start.map_or_else(
                        || "-".into(),
                        |n| format!("{}.", n.saturating_add(index as i64)),
                    );
                    format!("{marker} {}", plain_blocks(item).replace('\n', "\n  "))
                })
                .collect::<Vec<_>>()
                .join("\n"),
            Block::Quote(children) => plain_blocks(children)
                .lines()
                .map(|line| format!("> {line}"))
                .collect::<Vec<_>>()
                .join("\n"),
            Block::Table(rows) => plain_table(rows),
            Block::Preformatted(text) => text.clone(),
            Block::Rule => String::new(),
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn plain_table(rows: &[Vec<Cell>]) -> String {
    let mut occupied_until = Vec::new();
    let rows = rows
        .iter()
        .enumerate()
        .map(|(index, row)| {
            let mut fields = Vec::new();
            for cell in row {
                while occupied_until
                    .get(fields.len())
                    .is_some_and(|end| *end > index)
                {
                    fields.push(String::new());
                }
                let column = fields.len();
                let width = cell.columns.clamp(1, 1000) as usize;
                if occupied_until.len() < column + width {
                    occupied_until.resize(column + width, 0);
                }
                occupied_until[column..column + width]
                    .fill(index.saturating_add(cell.rows.clamp(1, 1000) as usize));
                fields.push(plain_blocks(&cell.blocks));
                fields.resize(column + width, String::new());
            }
            fields
        })
        .collect::<Vec<_>>();
    rows.into_iter()
        .map(|mut fields| {
            fields.resize(occupied_until.len(), String::new());
            fields.join("\t")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn safe_url(value: &str, image: bool) -> Option<String> {
    let value = value.trim();
    if value.is_empty() || value.chars().any(char::is_control) {
        return None;
    }
    match Url::parse(value) {
        Ok(url)
            if matches!(url.scheme(), "http" | "https")
                && url.username().is_empty()
                && url.password().is_none() =>
        {
            Some(value.into())
        }
        Ok(url) if !image && matches!(url.scheme(), "mailto" | "tel") => Some(value.into()),
        Ok(url)
            if image
                && url.scheme() == "data"
                && [
                    "image/png;base64,",
                    "image/jpeg;base64,",
                    "image/gif;base64,",
                    "image/webp;base64,",
                ]
                .iter()
                .any(|prefix| url.path().starts_with(prefix)) =>
        {
            Some(value.into())
        }
        Err(url::ParseError::RelativeUrlWithoutBase) => Some(value.into()),
        _ => None,
    }
}

fn formatting(element: ElementRef<'_>, inherited: &Inline) -> Inline {
    let mut run = inherited.clone();
    match element.value().name() {
        "b" | "strong" => run.style.bold = true,
        "i" | "em" => run.style.italic = true,
        "u" | "ins" => run.style.underline = true,
        "s" | "strike" | "del" => run.style.strikethrough = true,
        "a" => {
            run.link = element
                .value()
                .attr("href")
                .and_then(|url| safe_url(url, false))
        }
        "font" => {
            if let Some(colour) = element.value().attr("color") {
                run.style.colour = Some(colour.into());
            }
        }
        _ => {}
    }
    for (property, value) in element
        .value()
        .attr("style")
        .unwrap_or_default()
        .split(';')
        .filter_map(|entry| entry.split_once(':'))
    {
        let value = value.trim().trim_end_matches("!important").trim_end();
        let lower = value.to_ascii_lowercase();
        match property.trim().to_ascii_lowercase().as_str() {
            "color" if !value.is_empty() => run.style.colour = Some(value.into()),
            "font-weight" => {
                run.style.bold = matches!(lower.as_str(), "bold" | "bolder")
                    || lower.parse::<u16>().is_ok_and(|weight| weight >= 600)
            }
            "font-style" => run.style.italic = matches!(lower.as_str(), "italic" | "oblique"),
            "text-decoration" | "text-decoration-line" => {
                run.style.underline = lower
                    .split_ascii_whitespace()
                    .any(|part| part == "underline");
                run.style.strikethrough = lower
                    .split_ascii_whitespace()
                    .any(|part| part == "line-through");
            }
            _ => {}
        }
    }
    run
}

fn push_text(runs: &mut Vec<Inline>, text: &str, inherited: &Inline) {
    let mut output = String::new();
    let mut whitespace = runs
        .last()
        .is_none_or(|run| run.image.is_none() && run.text.ends_with([' ', '\n']));
    for ch in text.chars() {
        if ch.is_ascii_whitespace() {
            if !whitespace {
                output.push(' ');
            }
            whitespace = true;
        } else {
            output.push(ch);
            whitespace = false;
        }
    }
    if !output.is_empty() {
        runs.push(Inline {
            text: output,
            ..inherited.clone()
        });
    }
}

fn flush(output: &mut Vec<Block>, runs: &mut Vec<Inline>) {
    let paragraph = std::mem::take(runs);
    if visible_runs(&paragraph) {
        output.push(Block::Paragraph(paragraph));
    }
}

fn visible_runs(runs: &[Inline]) -> bool {
    runs.iter()
        .any(|run| run.image.is_some() || !run.text.trim().is_empty())
}

fn inert(tag: &str) -> bool {
    matches!(tag, "script" | "style" | "template" | "iframe" | "noscript")
}

fn preformatted(element: ElementRef<'_>, output: &mut String, depth: usize) {
    if depth >= 128 {
        return;
    }
    for node in element.children() {
        if let Some(text) = node.value().as_text() {
            output.push_str(text);
        } else if let Some(child) = ElementRef::wrap(node) {
            match child.value().name() {
                tag if inert(tag) => {}
                "br" => output.push('\n'),
                _ => preformatted(child, output, depth + 1),
            }
        }
    }
}

fn blocks(element: ElementRef<'_>, inherited: &Inline, depth: usize) -> Vec<Block> {
    let mut output = Vec::new();
    let mut runs = Vec::new();
    walk(element, inherited, &mut output, &mut runs, depth);
    flush(&mut output, &mut runs);
    output
}

fn walk(
    element: ElementRef<'_>,
    inherited: &Inline,
    output: &mut Vec<Block>,
    runs: &mut Vec<Inline>,
    depth: usize,
) {
    if depth >= 128 {
        log::warn!("PRONOTE HTML exceeds the supported nesting depth");
        return;
    }
    for node in element.children() {
        if let Some(text) = node.value().as_text() {
            push_text(runs, text, inherited);
            continue;
        }
        let Some(child) = ElementRef::wrap(node) else {
            continue;
        };
        let style = formatting(child, inherited);
        let tag = child.value().name();
        let block = match tag {
            tag if inert(tag) => continue,
            "br" => {
                runs.push(Inline {
                    text: "\n".into(),
                    ..style
                });
                continue;
            }
            "img" => {
                let image = child
                    .value()
                    .attr("src")
                    .and_then(|url| safe_url(url, true));
                let text = child.value().attr("alt").unwrap_or_default().into();
                runs.push(Inline {
                    text,
                    image,
                    ..style
                });
                continue;
            }
            "p" | "div" | "section" | "article" | "center" | "figure" | "figcaption" => {
                flush(output, runs);
                output.extend(blocks(child, &style, depth + 1));
                continue;
            }
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                let mut heading = Vec::new();
                walk(child, &style, &mut Vec::new(), &mut heading, depth + 1);
                if !visible_runs(&heading) {
                    continue;
                }
                Block::Heading(tag.as_bytes()[1] - b'0', heading)
            }
            "ol" | "ul" => Block::List {
                start: (tag == "ol").then(|| {
                    child
                        .value()
                        .attr("start")
                        .and_then(|value| value.parse().ok())
                        .unwrap_or(1)
                }),
                items: child
                    .child_elements()
                    .filter(|item| item.value().name() == "li")
                    .map(|item| blocks(item, &formatting(item, &style), depth + 1))
                    .collect(),
            },
            "blockquote" => Block::Quote(blocks(child, &style, depth + 1)),
            "table" => {
                flush(output, runs);
                for caption in child
                    .child_elements()
                    .filter(|part| part.value().name() == "caption")
                {
                    output.extend(blocks(caption, &formatting(caption, &style), depth + 1));
                }
                let rows: Vec<Vec<Cell>> = child
                    .child_elements()
                    .flat_map(|group| {
                        if matches!(group.value().name(), "thead" | "tbody" | "tfoot") {
                            let group_style = formatting(group, &style);
                            group
                                .child_elements()
                                .map(|row| (row, group_style.clone()))
                                .collect()
                        } else {
                            vec![(group, style.clone())]
                        }
                    })
                    .filter(|(row, _)| row.value().name() == "tr")
                    .map(|(row, group_style)| {
                        let style = formatting(row, &group_style);
                        row.child_elements()
                            .filter(|cell| matches!(cell.value().name(), "td" | "th"))
                            .map(|cell| {
                                let span = |name| {
                                    cell.value()
                                        .attr(name)
                                        .and_then(|v| v.parse().ok())
                                        .filter(|value| (1..=1000).contains(value))
                                        .unwrap_or(1)
                                };
                                Cell {
                                    header: cell.value().name() == "th",
                                    columns: span("colspan"),
                                    rows: span("rowspan"),
                                    blocks: blocks(cell, &formatting(cell, &style), depth + 1),
                                }
                            })
                            .collect()
                    })
                    .collect();
                if rows.iter().flatten().all(|cell| cell.blocks.is_empty()) {
                    continue;
                }
                Block::Table(rows)
            }
            "pre" => {
                let mut text = String::new();
                preformatted(child, &mut text, depth + 1);
                if text.trim().is_empty() {
                    continue;
                }
                Block::Preformatted(text)
            }
            "hr" => Block::Rule,
            _ => {
                walk(child, &style, output, runs, depth + 1);
                continue;
            }
        };
        flush(output, runs);
        output.push(block);
    }
}
