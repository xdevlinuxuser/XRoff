# XRoff — Xdev's Roff

**XRoff** is a remake of GNU groff that is *much* easier to use.
Write plain text with a tiny bit of markup, and XRoff turns it into
text, HTML, or real groff (so you can pipe it to PDF).

No `.PP`. No `\fB`. No sixty man pages. Just write.

## Quick start

Install with curl (precompiled binary, no Rust needed):

```sh
curl -sSf https://raw.githubusercontent.com/xdevlinuxuser/XRoff/main/install.sh | bash
xroff example.xroff
```

Or build from source:

```sh
cargo build --release
./target/release/xroff example.xroff                  # -> text
./target/release/xroff example.xroff -f html          # -> HTML
./target/release/xroff example.xroff -f groff | groff -ms -Tpdf > example.pdf
```

Or from stdin:

```sh
echo '# Hello **world**' | xroff -f html
```

## Syntax

Everything is optional — a file with no markup at all still works.

| You type | You get |
|---|---|
| `# Title` | Heading 1 |
| `## Section` | Heading 2 |
| `### Subsection` | Heading 3 |
| `**bold**` | Bold |
| `*italic*` | Italic |
| `` `code` `` | Inline code |
| `~~strike~~` | Strikethrough |
| `- item` | Bullet list |
| `1. item` | Numbered list |
| `> quoted text` | Blockquote |
| <code>``` ... ```</code> | Code block |
| `---` | Horizontal rule |
| `[text](url)` | Link |
| `![alt](src)` | Image |
| *(blank line)* | New paragraph |

Optional metadata at the very top of the file:

```
Title: My Document
Author: Xdev
Date: 2026-12-11
```

## CLI

```
xroff <INPUT> [-o OUTPUT] [-f text|html|groff] [-w WIDTH]
xroff --help / --version
```

- `-f` output format: `text` (default), `html`, `groff`
- `-o` write to a file instead of stdout
- `-w` wrap width for text output (default 72)
- Input `-` (or no file with piped stdin) reads from stdin

## Why?

groff is brilliant and battle-tested, but its syntax is famously
painful: everything is a `.command`, fonts are `\fB`, and you need
to learn dozens of macro packages before writing a paragraph.

XRoff keeps groff's superpower — beautiful typeset PDF output via
the real groff/`ms` macros — and throws away the pain. If you can
write a note, you can write XRoff.

## Project layout

```
Cargo.toml      package + binary definition (name: xroff)
src/xroff.rs    the whole program: parser + text/HTML/groff renderers + CLI
example.xroff   a tour of the syntax
tests/smoke.sh  smoke tests (sh tests/smoke.sh)
```

## Development

```sh
cargo build --release   # binary at target/release/xroff
sh tests/smoke.sh       # run the smoke tests
```

No dependencies. One file. Rust edition 2021.

## License

MIT — by Xdev.
