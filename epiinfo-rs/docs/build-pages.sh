#!/bin/sh
# Make docs/manual.html, language.html and coming-from-r.html from their .md files
# (needs pandoc). With a checkout of the gh-pages branch as argument, also put
# the documents on the website:
#   docs/build-pages.sh [path/to/gh-pages]
set -eu
site=${1:+$(cd "$1" && pwd)}
cd "$(dirname "$0")"
repo=https://github.com/jiraiya-hh/epi-info-sieben-rust-rebuild
blob=$repo/blob/rust-rebuild/epiinfo-rs

style=$(mktemp)
trap 'rm -f "$style"' EXIT
cat > "$style" <<'CSS'
<style>
:root { color-scheme: light dark; --ink: #1B2330; --bg: #fff; --tint: #F4F7FB; --line: #d9dfe8; --blue: #1F4F9A; }
@media (prefers-color-scheme: dark) { :root { --ink: #E6EAF0; --bg: #111318; --tint: #1C1F26; --line: #333a46; --blue: #A8D6FF; } }
html { background: var(--bg); }
body { font-family: "Segoe UI", "Noto Sans", "Noto Sans Myanmar", system-ui, sans-serif; color: var(--ink); background: var(--bg); max-width: 760px; margin: 32px auto; padding: 0 20px; line-height: 1.6; font-size: 17px; }
h1 { font-size: 30px; line-height: 1.2; color: var(--blue); }
h2 { font-size: 23px; margin-top: 56px; color: var(--blue); }
h3 { font-size: 18px; margin: 32px 0 8px; }
a { color: var(--blue); }
img { max-width: 100%; height: auto; }
code { background: var(--tint); padding: 1px 5px; border-radius: 4px; font-size: 15px; }
pre { background: var(--tint); padding: 12px 16px; border-radius: 6px; overflow-x: auto; }
pre code { padding: 0; background: none; }
blockquote { color: inherit; background: var(--tint); border-left: 3px solid var(--blue); margin: 24px 0; padding: 8px 16px; font-size: 15px; }
table { border-collapse: collapse; margin: 16px 0; display: block; overflow-x: auto; }
td, th { border: 1px solid var(--line); padding: 8px 12px; text-align: left; vertical-align: top; font-size: 15px; }
th { background: var(--tint); }
li { margin: 4px 0; }
@media print { body { max-width: none; font-size: 11pt; } h2 { break-after: avoid; } table, pre { break-inside: avoid; } }
</style>
CSS

# the picture goes in by itself, so the page also works offline
sed -e 's|(\.\./apps/launcher/src/guide\.html)|(guide.html)|' \
    -e "s|(\.\./README\.md|($blob/README.md|" \
    -e "s|(analysis-explained\.md)|($blob/docs/analysis-explained.md)|" \
    -e "s|(sending-records\.md\(#[a-z-]*\)*)|($blob/docs/sending-records.md\1)|" \
    -e "s|(coming-from-r\.md)|($blob/docs/coming-from-r.md)|" \
    -e 's|(manual/\([a-z]*\.csv\))|(\1)|' manual.md |
	pandoc -f gfm -t html5 -s --embed-resources --no-highlight \
		--metadata pagetitle="Epi Info Sieben: user manual" \
		--metadata lang=en -H "$style" -o manual.html

sed -e 's|(manual\.md)|(manual.html)|g' -e 's|(manual/\([a-z]*\.csv\))|(\1)|g' language.md |
	pandoc -f gfm -t html5 -s --embed-resources --no-highlight \
		--metadata pagetitle="The Epi Info language" \
		--metadata lang=en -H "$style" -o language.html

# the R page takes the look of the guide; a row with one bold cell is a heading
{
	echo '<!doctype html>'
	echo '<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">'
	echo '<title>Coming from R · Epi Info Sieben</title>'
	sed -n '/^<style>/,/^<\/style>/p' ../apps/launcher/src/guide.html | sed 's|</style>.*||'
	echo 'td, th { vertical-align: top; } tbody th { background: var(--note); }'
	echo '</style></head><body>'
	pandoc -f gfm -t html5 --no-highlight coming-from-r.md | tr '\n' ' ' | sed -E \
		-e 's|<tr>\s*<td[^>]*><strong>([^<]*)</strong></td>\s*<td[^>]*></td>\s*<td[^>]*></td>\s*</tr>|<tr><th colspan="3">\1</th></tr>|g' \
		-e 's|</tr>|</tr>\n|g'
	echo '</body></html>'
} > coming-from-r.html

[ -n "$site" ] || exit 0

# all pictures are taken together; the start window's version tells their age
version=$(sed -n 's/^version = "\(.*\)"/\1/p' ../Cargo.toml | head -1)
grep -q "the start window of $version\.$" brand/README.md || {
	echo "Take the start window pictures again: they are not of $version." >&2
	exit 1
}
cp brand/start-window-light.png brand/start-window-dark.png "$site/img/"
cp form-designer.png analysis-window.png dashboard.png statcalc.png map-johnsnow.png "$site/img/"
# dress PAGE: the home page's bar above it and the contents beside it (docs.css
# and docs.js, on the gh-pages branch). The offline pages stay plain.
dress() {
	bar='<header class="bar"><a class="brand" href="index.html"><picture><source media="(prefers-color-scheme: dark)" srcset="img/egret-line-light.png"><img src="img/egret-line-blue.png" alt="" width="34" height="32"></picture><span>Epi Info Sieben</span></a><nav><a href="manual.html">Manual</a><a href="language.html">Language</a><a href="guide.html">Guide</a><a href="commands.html">Commands</a></nav></header>'
	bar=$(echo "$bar" | sed "s|<a href=\"$1.html\"|& aria-current=\"page\"|")
	look='<link rel="stylesheet" href="style.css"><link rel="stylesheet" href="docs.css"><script src="docs.js" defer></script>'
	contents='<aside class="toc"><details><summary>Contents</summary></details></aside>'
	sed -e "s|</head>|$look</head>|" \
		-e "s|<body>|<body>$bar<div class=\"doc\">$contents<main>|" \
		-e 's|</body>|</main></div></body>|'
}
cp manual/*.csv "$site/"
mkdir -p "$site/pictures"
cp pictures/*.svg "$site/pictures/"
for page in manual language commands coming-from-r; do
	dress "$page" < "$page.html" > "$site/$page.html"
done
sed 's|\.\./\.\./\.\./docs/||g' ../apps/launcher/src/guide.html | dress guide > "$site/guide.html"
