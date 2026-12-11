#!/bin/sh
# Smoke tests for XRoff — run: sh tests/smoke.sh
set -eu
BIN=${BIN:-./target/release/xroff}
fail=0
check() { # name, haystack, needle
  case "$2" in *"$3"*) echo "ok - $1";; *) echo "FAIL - $1 (missing: $3)"; fail=1;; esac
}
check_not() {
  case "$2" in *"$3"*) echo "FAIL - $1 (unexpected: $3)"; fail=1;; *) echo "ok - $1";; esac
}

T=$(printf '# Title\n\nHello **bold** and *italic* and `code`.\n\n- one\n- two\n\n1. first\n2. second\n\n> quoted\n\n---\n\n```\ncode <block>\n```\n')
HTML=$(printf '%s' "$T" | $BIN -f html)
check "h1"        "$HTML" "<h1>Title</h1>"
check "bold"      "$HTML" "<strong>bold</strong>"
check "italic"    "$HTML" "<em>italic</em>"
check "code"      "$HTML" "<code>code</code>"
check "ul"        "$HTML" "<ul>"
check "ol"        "$HTML" "<ol>"
check "quote"     "$HTML" "<blockquote>"
check "hr"        "$HTML" "<hr>"
check "pre"       "$HTML" "<pre><code>code &lt;block&gt;</code></pre>"
check_not "no raw #" "$HTML" "# Title"

TEXT=$(printf '%s' "$T" | $BIN -f text)
check "text bold" "$TEXT" "**bold**"
check "text list" "$TEXT" "- one"

GROFF=$(printf '%s' "$T" | $BIN -f groff)
check "groff PP"  "$GROFF" ".PP"
check "groff bold" "$GROFF" '\fBbold\fP'

# unclosed markup must not hang and must stay literal
UNCLOSED=$(printf 'a **unclosed and `unclosed\n' | timeout 5 $BIN -f html)
check "unclosed literal" "$UNCLOSED" "**unclosed"

# empty input renders an empty document
EMPTY=$(printf '' | $BIN -f html)
check "empty ok" "$EMPTY" "</html>"

# nested inline
NESTED=$(printf '**bold *it* end**\n' | $BIN -f html)
check "nested" "$NESTED" "<strong>bold <em>it</em> end</strong>"

# link + image
LINK=$(printf '[text](https://example.com) ![alt](img.png)\n' | $BIN -f html)
check "link"  "$LINK" '<a href="https://example.com">text</a>'
check "image" "$LINK" '<img src="img.png" alt="alt">'

# metadata
META=$(printf 'Title: My Doc\nAuthor: Xdev\n\nBody\n' | $BIN -f html)
check "meta title tag" "$META" "<title>My Doc</title>"
check "meta author"    "$META" 'class="author"'

# groff output must be accepted by groff -ms
printf '# T\n\nHello **world**\n' | $BIN -f groff | groff -ms -Tpdf > /dev/null 2>&1 && echo "ok - groff pdf" || { echo "FAIL - groff pdf"; fail=1; }

exit $fail
