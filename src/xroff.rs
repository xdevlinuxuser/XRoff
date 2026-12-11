// XRoff — Xdev's Roff
// A dead-simple document formatter. Easier than groff, easier than Markdown.
// Read plain text with tiny markup, write text / HTML / groff (for PDF via groff).
//
// Syntax (everything is optional — plain text just works):
//   # Title            -> heading 1
//   ## Section         -> heading 2
//   ### Subsection     -> heading 3
//   **bold**  *italic*  `code`  ~~strike~~
//   - item             -> bullet list
//   1. item            -> numbered list
//   > quoted text      -> blockquote
//   ```                -> code block (until next ```)
//   ---                -> horizontal rule
//   [link text](url)   -> link
//   ![alt](src)        -> image
//   Title: My Doc      -> metadata (only before first blank line / content)
//   Author: Xdev
//   Blank line         -> new paragraph

use std::env;
use std::fs;
use std::io::{self, IsTerminal, Read, Write};
use std::process::exit;

const VERSION: &str = "0.1.0";

#[derive(Debug, Clone, PartialEq)]
enum Inline {
    Text(String),
    Bold(Vec<Inline>),
    Italic(Vec<Inline>),
    Code(String),
    Strike(Vec<Inline>),
    Link { text: Vec<Inline>, url: String },
    Image { alt: String, src: String },
    Break,
}

#[derive(Debug, Clone, PartialEq)]
enum Block {
    Heading { level: u8, text: Vec<Inline> },
    Para(Vec<Inline>),
    BulletList(Vec<Vec<Inline>>),
    NumberList(Vec<Vec<Inline>>),
    Quote(Vec<Block>),
    CodeBlock(String),
    Rule,
}

#[derive(Debug, Default, Clone)]
struct Meta {
    title: Option<String>,
    author: Option<String>,
    date: Option<String>,
}

#[derive(Debug, Default)]
struct Doc {
    meta: Meta,
    blocks: Vec<Block>,
}

// ---------- inline parsing ----------

fn find_closing(s: &str, start: usize, delim: &str) -> Option<usize> {
    s[start..].find(delim).map(|i| start + i)
}

fn parse_inline(s: &str) -> Vec<Inline> {
    let mut out: Vec<Inline> = Vec::new();
    let mut text = String::new();
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0usize;
    let flush = |text: &mut String, out: &mut Vec<Inline>| {
        if !text.is_empty() {
            out.push(Inline::Text(std::mem::take(text)));
        }
    };
    while i < chars.len() {
        let rest: String = chars[i..].iter().collect();
        // image ![alt](src)
        if rest.starts_with("![") {
            if let Some(close_b) = rest.find("](") {
                if let Some(close_p) = rest[close_b + 2..].find(')') {
                    let alt = &rest[2..close_b];
                    let src = &rest[close_b + 2..close_b + 2 + close_p];
                    flush(&mut text, &mut out);
                    out.push(Inline::Image { alt: alt.to_string(), src: src.to_string() });
                    i += close_b + 2 + close_p + 1;
                    continue;
                }
            }
        }
        // link [text](url)
        if rest.starts_with('[') {
            if let Some(close_b) = rest.find("](") {
                if let Some(close_p) = rest[close_b + 2..].find(')') {
                    let inner = &rest[1..close_b];
                    let url = &rest[close_b + 2..close_b + 2 + close_p];
                    flush(&mut text, &mut out);
                    out.push(Inline::Link { text: parse_inline(inner), url: url.to_string() });
                    i += close_b + 2 + close_p + 1;
                    continue;
                }
            }
        }
        // code `...`
        if chars[i] == '`' {
            let after: String = chars[i + 1..].iter().collect();
            if let Some(end) = after.find('`') {
                flush(&mut text, &mut out);
                out.push(Inline::Code(after[..end].to_string()));
                i += 1 + end + 1;
                continue;
            }
        }
        // bold **...**
        if rest.starts_with("**") {
            if let Some(end) = find_closing(&rest, 2, "**") {
                if end > 2 {
                    flush(&mut text, &mut out);
                    out.push(Inline::Bold(parse_inline(&rest[2..end])));
                    i += end + 2;
                    continue;
                }
            }
        }
        // strike ~~...~~
        if rest.starts_with("~~") {
            if let Some(end) = find_closing(&rest, 2, "~~") {
                if end > 2 {
                    flush(&mut text, &mut out);
                    out.push(Inline::Strike(parse_inline(&rest[2..end])));
                    i += end + 2;
                    continue;
                }
            }
        }
        // italic *...*
        if chars[i] == '*' {
            let after: String = chars[i + 1..].iter().collect();
            if let Some(end) = after.find('*') {
                if end > 0 {
                    flush(&mut text, &mut out);
                    out.push(Inline::Italic(parse_inline(&after[..end])));
                    i += 1 + end + 1;
                    continue;
                }
            }
        }
        // hard break: two trailing spaces handled at block level; backslash break
        if chars[i] == '\\' && i + 1 < chars.len() && chars[i + 1] == '\n' {
            flush(&mut text, &mut out);
            out.push(Inline::Break);
            i += 2;
            continue;
        }
        text.push(chars[i]);
        i += 1;
    }
    flush(&mut text, &mut out);
    out
}

// ---------- block parsing ----------

fn heading_level(line: &str) -> Option<(u8, &str)> {
    let t = line.trim_end();
    if let Some(rest) = t.strip_prefix("### ") {
        Some((3, rest))
    } else if let Some(rest) = t.strip_prefix("## ") {
        Some((2, rest))
    } else if let Some(rest) = t.strip_prefix("# ") {
        Some((1, rest))
    } else if t == "#" || t == "##" || t == "###" {
        Some((t.len() as u8, ""))
    } else {
        None
    }
}

fn is_numbered(line: &str) -> Option<&str> {
    // "1. text" / "12. text"
    let t = line.trim_start();
    let mut idx = 0;
    for c in t.chars() {
        if c.is_ascii_digit() { idx += c.len_utf8(); } else { break; }
    }
    if idx > 0 {
        let rest = &t[idx..];
        if let Some(r) = rest.strip_prefix(". ") {
            return Some(r);
        }
        if rest == "." { return Some(""); }
    }
    None
}

fn parse_blocks(lines: &[String]) -> Vec<Block> {
    let mut blocks: Vec<Block> = Vec::new();
    let mut i = 0usize;
    while i < lines.len() {
        let line = &lines[i];
        let trimmed = line.trim();
        if trimmed.is_empty() { i += 1; continue; }

        // code fence
        if trimmed.starts_with("```") {
            i += 1;
            let mut code = String::new();
            while i < lines.len() && !lines[i].trim().starts_with("```") {
                code.push_str(&lines[i]);
                code.push('\n');
                i += 1;
            }
            if i < lines.len() { i += 1; }
            blocks.push(Block::CodeBlock(code.trim_end_matches('\n').to_string()));
            continue;
        }

        // horizontal rule
        if trimmed == "---" || trimmed == "***" || trimmed == "___" {
            blocks.push(Block::Rule);
            i += 1;
            continue;
        }

        // heading
        if let Some((level, rest)) = heading_level(line) {
            blocks.push(Block::Heading { level, text: parse_inline(rest.trim()) });
            i += 1;
            continue;
        }

        // blockquote: consecutive > lines, parsed recursively
        if trimmed.starts_with('>') {
            let mut inner: Vec<String> = Vec::new();
            while i < lines.len() {
                let l = lines[i].trim_start();
                if let Some(r) = l.strip_prefix('>') {
                    inner.push(r.strip_prefix(' ').unwrap_or(r).to_string());
                    i += 1;
                } else { break; }
            }
            blocks.push(Block::Quote(parse_blocks(&inner)));
            continue;
        }

        // bullet list
        if trimmed.starts_with("- ") || trimmed.starts_with("* ") {
            let mut items = Vec::new();
            while i < lines.len() {
                let t = lines[i].trim_start();
                if let Some(r) = t.strip_prefix("- ").or_else(|| t.strip_prefix("* ")) {
                    items.push(parse_inline(r.trim()));
                    i += 1;
                } else { break; }
            }
            blocks.push(Block::BulletList(items));
            continue;
        }

        // numbered list
        if is_numbered(line).is_some() {
            let mut items = Vec::new();
            while i < lines.len() {
                if let Some(r) = is_numbered(&lines[i]) {
                    items.push(parse_inline(r.trim()));
                    i += 1;
                } else { break; }
            }
            blocks.push(Block::NumberList(items));
            continue;
        }

        // paragraph: until blank line or a block starter
        let mut para_lines: Vec<String> = Vec::new();
        while i < lines.len() {
            let l = &lines[i];
            let t = l.trim();
            if t.is_empty() { break; }
            if !para_lines.is_empty() {
                if t.starts_with("```") || heading_level(l).is_some()
                    || t == "---" || t == "***" || t == "___"
                    || t.starts_with('>')
                    || t.starts_with("- ") || t.starts_with("* ")
                    || is_numbered(l).is_some() {
                    break;
                }
            }
            para_lines.push(l.trim().to_string());
            i += 1;
        }
        let joined = para_lines.join(" ");
        blocks.push(Block::Para(parse_inline(&joined)));
    }
    blocks
}

fn parse_doc(input: &str) -> Doc {
    let lines: Vec<String> = input.lines().map(|s| s.to_string()).collect();
    let mut meta = Meta::default();
    let mut start = 0usize;
    // metadata only at very top, before first blank line
    let mut j = 0usize;
    while j < lines.len() {
        let t = lines[j].trim();
        if t.is_empty() { j += 1; break; }
        let lower = t.to_lowercase();
        if let Some(v) = lower.strip_prefix("title:") {
            meta.title = Some(t[6..].trim().to_string());
            let _ = v;
        } else if lower.starts_with("author:") {
            meta.author = Some(t[7..].trim().to_string());
        } else if lower.starts_with("date:") {
            meta.date = Some(t[5..].trim().to_string());
        } else {
            break;
        }
        j += 1;
    }
    // only consume metadata lines if we found at least one and next line is blank or EOF-ish
    if meta.title.is_some() || meta.author.is_some() || meta.date.is_some() {
        start = j;
    }
    Doc { meta, blocks: parse_blocks(&lines[start..]) }
}

// ---------- helpers ----------

fn esc_html(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
        .replace('"', "&quot;")
}
fn esc_groff(s: &str) -> String {
    // groff: backslash escapes, leading . or ' would start a command
    let mut out = String::new();
    for (idx, c) in s.chars().enumerate() {
        match c {
            '\\' => out.push_str("\\e"),
            _ => {
                if idx == 0 && (c == '.' || c == '\'') { out.push_str("\\&"); }
                out.push(c);
            }
        }
    }
    out
}
fn wrap_text(s: &str, width: usize) -> Vec<String> {
    if width == 0 { return vec![s.to_string()]; }
    let mut lines = Vec::new();
    let mut cur = String::new();
    for word in s.split_whitespace() {
        if cur.is_empty() {
            cur = word.to_string();
        } else if cur.chars().count() + 1 + word.chars().count() <= width {
            cur.push(' ');
            cur.push_str(word);
        } else {
            lines.push(cur);
            cur = word.to_string();
        }
    }
    if !cur.is_empty() || lines.is_empty() { lines.push(cur); }
    lines
}
fn inline_plain(inlines: &[Inline]) -> String {
    let mut s = String::new();
    for n in inlines {
        match n {
            Inline::Text(t) => s.push_str(t),
            Inline::Bold(v) | Inline::Italic(v) | Inline::Strike(v) => s.push_str(&inline_plain(v)),
            Inline::Code(c) => s.push_str(c),
            Inline::Link { text, url } => {
                let t = inline_plain(text);
                if t == *url { s.push_str(&t); } else { s.push_str(&format!("{} ({})", t, url)); }
            }
            Inline::Image { alt, src } => s.push_str(&format!("[image: {} {}]", alt, src)),
            Inline::Break => s.push('\n'),
        }
    }
    s
}

// ---------- HTML renderer ----------

fn inline_html(inlines: &[Inline]) -> String {
    let mut s = String::new();
    for n in inlines {
        match n {
            Inline::Text(t) => s.push_str(&esc_html(t)),
            Inline::Bold(v) => { s.push_str("<strong>"); s.push_str(&inline_html(v)); s.push_str("</strong>"); }
            Inline::Italic(v) => { s.push_str("<em>"); s.push_str(&inline_html(v)); s.push_str("</em>"); }
            Inline::Strike(v) => { s.push_str("<del>"); s.push_str(&inline_html(v)); s.push_str("</del>"); }
            Inline::Code(c) => { s.push_str("<code>"); s.push_str(&esc_html(c)); s.push_str("</code>"); }
            Inline::Link { text, url } => {
                s.push_str(&format!("<a href=\"{}\">", esc_html(url)));
                s.push_str(&inline_html(text));
                s.push_str("</a>");
            }
            Inline::Image { alt, src } => {
                s.push_str(&format!("<img src=\"{}\" alt=\"{}\">", esc_html(src), esc_html(alt)));
            }
            Inline::Break => s.push_str("<br>\n"),
        }
    }
    s
}

fn blocks_html(blocks: &[Block]) -> String {
    let mut s = String::new();
    for b in blocks {
        match b {
            Block::Heading { level, text } => {
                s.push_str(&format!("<h{}>{}</h{}>\n", level, inline_html(text), level));
            }
            Block::Para(v) => { s.push_str(&format!("<p>{}</p>\n", inline_html(v))); }
            Block::BulletList(items) => {
                s.push_str("<ul>\n");
                for it in items { s.push_str(&format!("<li>{}</li>\n", inline_html(it))); }
                s.push_str("</ul>\n");
            }
            Block::NumberList(items) => {
                s.push_str("<ol>\n");
                for it in items { s.push_str(&format!("<li>{}</li>\n", inline_html(it))); }
                s.push_str("</ol>\n");
            }
            Block::Quote(inner) => {
                s.push_str("<blockquote>\n");
                s.push_str(&blocks_html(inner));
                s.push_str("</blockquote>\n");
            }
            Block::CodeBlock(c) => {
                s.push_str(&format!("<pre><code>{}</code></pre>\n", esc_html(c)));
            }
            Block::Rule => s.push_str("<hr>\n"),
        }
    }
    s
}

fn render_html(doc: &Doc) -> String {
    let title = doc.meta.title.clone().unwrap_or_else(|| "XRoff Document".to_string());
    let mut s = String::new();
    s.push_str("<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n");
    s.push_str(&format!("<title>{}</title>\n", esc_html(&title)));
    s.push_str("<style>body{font-family:system-ui,sans-serif;max-width:44em;margin:2em auto;padding:0 1em;line-height:1.6}pre{background:#f4f4f4;padding:1em;overflow-x:auto}code{background:#f4f4f4;padding:.1em .3em}pre code{background:none;padding:0}blockquote{border-left:4px solid #ccc;margin-left:0;padding-left:1em;color:#444}hr{border:none;border-top:1px solid #ccc}</style>\n");
    s.push_str("</head>\n<body>\n");
    if doc.meta.title.is_some() {
        s.push_str(&format!("<h1>{}</h1>\n", esc_html(doc.meta.title.as_deref().unwrap())));
    }
    if doc.meta.author.is_some() || doc.meta.date.is_some() {
        s.push_str("<p class=\"meta\">");
        if let Some(a) = &doc.meta.author { s.push_str(&format!("<span class=\"author\">{}</span>", esc_html(a))); }
        if let Some(d) = &doc.meta.date { s.push_str(&format!(" <span class=\"date\">{}</span>", esc_html(d))); }
        s.push_str("</p>\n");
    }
    s.push_str(&blocks_html(&doc.blocks));
    s.push_str("</body>\n</html>\n");
    s
}

// ---------- text renderer ----------

fn inline_text(inlines: &[Inline]) -> String {
    let mut s = String::new();
    for n in inlines {
        match n {
            Inline::Text(t) => s.push_str(t),
            Inline::Bold(v) => { s.push_str("**"); s.push_str(&inline_text(v)); s.push_str("**"); }
            Inline::Italic(v) => { s.push_str("*"); s.push_str(&inline_text(v)); s.push_str("*"); }
            Inline::Strike(v) => { s.push_str("~~"); s.push_str(&inline_text(v)); s.push_str("~~"); }
            Inline::Code(c) => { s.push('`'); s.push_str(c); s.push('`'); }
            Inline::Link { text, url } => {
                let t = inline_text(text);
                if t == *url { s.push_str(&t); } else { s.push_str(&format!("{} ({})", t, url)); }
            }
            Inline::Image { alt, src } => s.push_str(&format!("[image: {} {}]", alt, src)),
            Inline::Break => s.push('\n'),
        }
    }
    s
}

fn blocks_text(blocks: &[Block], width: usize) -> String {
    let mut s = String::new();
    for b in blocks {
        match b {
            Block::Heading { level, text } => {
                let t = inline_plain(text);
                let hashes = "#".repeat(*level as usize);
                s.push_str(&format!("{} {}\n\n", hashes, t));
            }
            Block::Para(v) => {
                let t = inline_text(v);
                for line in wrap_text(&t, width) { s.push_str(&line); s.push('\n'); }
                s.push('\n');
            }
            Block::BulletList(items) => {
                for it in items { s.push_str(&format!("- {}\n", inline_text(it))); }
                s.push('\n');
            }
            Block::NumberList(items) => {
                for (idx, it) in items.iter().enumerate() {
                    s.push_str(&format!("{}. {}\n", idx + 1, inline_text(it)));
                }
                s.push('\n');
            }
            Block::Quote(inner) => {
                let inner_s = blocks_text(inner, width.saturating_sub(2));
                let trimmed = inner_s.trim_end_matches('\n');
                for line in trimmed.lines() {
                    if line.is_empty() { s.push_str(">\n"); } else { s.push_str(&format!("> {}\n", line)); }
                }
                s.push('\n');
            }
            Block::CodeBlock(c) => {
                s.push_str(c);
                s.push_str("\n\n");
            }
            Block::Rule => s.push_str("---\n\n"),
        }
    }
    s
}

fn render_text(doc: &Doc, width: usize) -> String {
    let mut s = String::new();
    if let Some(t) = &doc.meta.title { s.push_str(&format!("{}\n", t)); s.push_str(&"=".repeat(t.chars().count().max(1))); s.push('\n'); }
    if let Some(a) = &doc.meta.author { s.push_str(&format!("By {}\n", a)); }
    if let Some(d) = &doc.meta.date { s.push_str(&format!("{}\n", d)); }
    if doc.meta.title.is_some() || doc.meta.author.is_some() || doc.meta.date.is_some() { s.push('\n'); }
    s.push_str(&blocks_text(&doc.blocks, width));
    s
}

// ---------- groff renderer ----------
// Emits real roff using the classic `ms` macros so users can pipe to PDF:
//   xroff doc.xroff -f groff | groff -ms -pdf - > doc.pdf

fn inline_groff(inlines: &[Inline]) -> String {
    let mut s = String::new();
    for n in inlines {
        match n {
            Inline::Text(t) => s.push_str(&esc_groff(t)),
            Inline::Bold(v) => { s.push_str("\\fB"); s.push_str(&inline_groff(v)); s.push_str("\\fP"); }
            Inline::Italic(v) => { s.push_str("\\fI"); s.push_str(&inline_groff(v)); s.push_str("\\fP"); }
            Inline::Strike(v) => { s.push_str("\\f[CB]"); s.push_str(&inline_groff(v)); s.push_str("\\fP"); }
            Inline::Code(c) => { s.push_str("\\f[CB]"); s.push_str(&esc_groff(c)); s.push_str("\\fP"); }
            Inline::Link { text, url } => {
                s.push_str(&inline_groff(text));
                s.push_str(&format!(" <{}>", esc_groff(url)));
            }
            Inline::Image { alt, src } => s.push_str(&format!("[image: {} {}]", esc_groff(alt), esc_groff(src))),
            Inline::Break => s.push_str("\n.br\n"),
        }
    }
    s
}

fn blocks_groff(blocks: &[Block]) -> String {
    let mut s = String::new();
    for b in blocks {
        match b {
            Block::Heading { level, text } => {
                match level {
                    1 => s.push_str(&format!(".NH 0\n{}\n", inline_groff(text))),
                    2 => s.push_str(&format!(".NH 1\n{}\n", inline_groff(text))),
                    _ => s.push_str(&format!(".NH 2\n{}\n", inline_groff(text))),
                }
            }
            Block::Para(v) => { s.push_str(".PP\n"); s.push_str(&inline_groff(v)); s.push_str("\n"); }
            Block::BulletList(items) => {
                s.push_str(".IP \\[bu] 2\n");
                for (idx, it) in items.iter().enumerate() {
                    if idx > 0 { s.push_str(".IP \\[bu] 2\n"); }
                    s.push_str(&inline_groff(it)); s.push('\n');
                }
            }
            Block::NumberList(items) => {
                for (idx, it) in items.iter().enumerate() {
                    s.push_str(&format!(".IP {}. 4\n", idx + 1));
                    s.push_str(&inline_groff(it)); s.push('\n');
                }
            }
            Block::Quote(inner) => {
                s.push_str(".IP\n");
                s.push_str(&blocks_groff(inner));
            }
            Block::CodeBlock(c) => {
                s.push_str(".LP\n.nf\n.ft CB\n");
                s.push_str(&esc_groff(c));
                s.push_str("\n.ft P\n.fi\n");
            }
            Block::Rule => s.push_str(".PP\n.ce\n* * *\n"),
        }
    }
    s
}

fn render_groff(doc: &Doc) -> String {
    let mut s = String::from("'\" XRoff document\n");
    // .TH is a man-page macro (needs .TS/.SH); omit for -ms documents
    let _ = ();
    if let Some(t) = &doc.meta.title {
        s.push_str(&format!(".TL\n{}\n", esc_groff(t)));
    }
    if let Some(a) = &doc.meta.author {
        s.push_str(&format!(".AU\n{}\n", esc_groff(a)));
    }
    if let Some(d) = &doc.meta.date {
        s.push_str(&format!(".ND\n{}\n", esc_groff(d)));
    }
    s.push_str(&blocks_groff(&doc.blocks));
    s
}

// ---------- CLI ----------

fn print_help() {
    println!("XRoff {} — Xdev's Roff", VERSION);
    println!();
    println!("A dead-simple document formatter. Easier than groff, easier than Markdown.");
    println!();
    println!("USAGE:");
    println!("  xroff <INPUT> [-o OUTPUT] [-f text|html|groff]");
    println!("  xroff -f html < doc.xroff > doc.html");
    println!();
    println!("OPTIONS:");
    println!("  -o <FILE>     Write output to FILE instead of stdout");
    println!("  -f <FORMAT>   Output format: text (default), html, groff");
    println!("  -w <WIDTH>    Wrap text width for text output (default 72)");
    println!("  --help, -h    Show this help");
    println!("  --version, -V Show version");
    println!();
    println!("SYNTAX (all optional, plain text works):");
    println!("  # Title        ## Section       ### Subsection");
    println!("  **bold**  *italic*  `code`  ~~strike~~");
    println!("  - bullet       1. numbered      > quote");
    println!("  ``` code block ```              ---  rule");
    println!("  [text](url)    ![alt](src)");
    println!("  Title: ... / Author: ... / Date: ...  (metadata at top)");
    println!();
    println!("EXAMPLES:");
    println!("  xroff example.xroff");
    println!("  xroff example.xroff -f html -o example.html");
    println!("  xroff example.xroff -f groff | groff -ms -Tpdf > example.pdf");
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let mut input: Option<String> = None;
    let mut output: Option<String> = None;
    let mut format = "text".to_string();
    let mut width: usize = 72;
    let mut i = 0usize;
    while i < args.len() {
        let a = &args[i];
        match a.as_str() {
            "--help" | "-h" => { print_help(); return; }
            "--version" | "-V" | "-v" => { println!("XRoff {} — Xdev's Roff", VERSION); return; }
            "-o" => {
                i += 1;
                if i >= args.len() { eprintln!("xroff: -o needs a file"); exit(2); }
                output = Some(args[i].clone());
            }
            "-f" => {
                i += 1;
                if i >= args.len() { eprintln!("xroff: -f needs a format"); exit(2); }
                format = args[i].to_lowercase();
            }
            "-w" => {
                i += 1;
                if i >= args.len() { eprintln!("xroff: -w needs a width"); exit(2); }
                width = args[i].parse().unwrap_or(72);
            }
            "-" => { input = Some("-".to_string()); }
            _ if a.starts_with('-') && a.len() > 1 => {
                // combined short flags like -oFILE handled simply: unknown -> error
                eprintln!("xroff: unknown option '{}'", a);
                eprintln!("Try 'xroff --help'");
                exit(2);
            }
            _ => {
                if input.is_some() { eprintln!("xroff: unexpected extra argument '{}'", a); exit(2); }
                input = Some(a.clone());
            }
        }
        i += 1;
    }

    if !matches!(format.as_str(), "text" | "html" | "groff") {
        eprintln!("xroff: unknown format '{}' (use text, html, or groff)", format);
        exit(2);
    }

    let source = match &input {
        None => {
            // no file: if stdin is a pipe, read it; else show help
            let mut buf = String::new();
            let piped = !io::stdin().is_terminal();
            if io::stdin().read_to_string(&mut buf).is_ok() && (piped || !buf.is_empty()) {
                buf
            } else {
                print_help();
                return;
            }
        }
        Some(p) if p == "-" => {
            let mut buf = String::new();
            io::stdin().read_to_string(&mut buf).expect("failed to read stdin");
            buf
        }
        Some(p) => match fs::read_to_string(p) {
            Ok(s) => s,
            Err(e) => { eprintln!("xroff: cannot read '{}': {}", p, e); exit(1); }
        },
    };

    let doc = parse_doc(&source);
    let rendered = match format.as_str() {
        "html" => render_html(&doc),
        "groff" => render_groff(&doc),
        _ => render_text(&doc, width),
    };

    match &output {
        Some(p) => {
            if let Err(e) = fs::write(p, &rendered) {
                eprintln!("xroff: cannot write '{}': {}", p, e);
                exit(1);
            }
        }
        None => {
            let stdout = io::stdout();
            let mut h = stdout.lock();
            let _ = h.write_all(rendered.as_bytes());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heading_levels() {
        let d = parse_doc("# One\n\n## Two\n\n### Three\n");
        assert_eq!(d.blocks.len(), 3);
        assert!(matches!(d.blocks[0], Block::Heading { level: 1, .. }));
        assert!(matches!(d.blocks[1], Block::Heading { level: 2, .. }));
        assert!(matches!(d.blocks[2], Block::Heading { level: 3, .. }));
    }

    #[test]
    fn inline_nesting() {
        let v = parse_inline("a **b *c* d** e");
        let h = inline_html(&v);
        assert!(h.contains("<strong>b <em>c</em> d</strong>"), "got: {}", h);
    }

    #[test]
    fn unclosed_markup_is_literal() {
        let v = parse_inline("a **unclosed");
        assert_eq!(inline_plain(&v), "a **unclosed");
    }

    #[test]
    fn lists_and_quote() {
        let d = parse_doc("- a\n- b\n\n1. x\n2. y\n\n> q\n");
        assert!(matches!(d.blocks[0], Block::BulletList(_)));
        assert!(matches!(d.blocks[1], Block::NumberList(_)));
        assert!(matches!(d.blocks[2], Block::Quote(_)));
    }

    #[test]
    fn metadata_only_at_top() {
        let d = parse_doc("Title: T\nAuthor: A\n\nBody\n\nTitle: not meta\n");
        assert_eq!(d.meta.title.as_deref(), Some("T"));
        assert_eq!(d.meta.author.as_deref(), Some("A"));
        let h = render_html(&d);
        assert!(h.contains("<title>T</title>"));
        assert!(h.contains("Title: not meta"));
    }

    #[test]
    fn empty_doc_renders() {
        let d = parse_doc("");
        assert!(render_html(&d).contains("</html>"));
        assert!(render_groff(&d).len() > 0);
    }

    #[test]
    fn groff_escapes_backslash() {
        let d = parse_doc("a \\fB b\n");
        let g = render_groff(&d);
        assert!(g.contains("\\efB"), "got: {}", g);
    }
}
