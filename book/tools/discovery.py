"""Publish the book's Markdown and canonical URLs in mdBook reading order."""

from pathlib import Path
import re
from urllib.parse import urljoin
from xml.etree import ElementTree as ET

BOOK = Path(__file__).resolve().parents[1]
BUILD = BOOK / "build"
DOCS = BUILD / "docs"
SITE = "https://koel.viswa.space"
REPO = "https://github.com/justanotherbyte/koel"

index = [f"""# Koel

> Koel is a Rust library for describing digital circuits, testing them in Rust and generating Verilog or SystemVerilog.

The API is in alpha. The book is incomplete. Consult the source and tests for current behavior.

## Start here

- [Koel homepage]({SITE}/)
- [Quick start]({SITE}/index.md): Install Koel and emit Verilog for a small adder.
- [Full documentation]({SITE}/llms-full.txt): All chapters with Rust examples and generated Verilog.

## Documentation
"""]
full = [(BUILD / "index.md").read_text().strip()]
sitemap = ET.Element("urlset", xmlns="http://www.sitemaps.org/schemas/sitemap/0.9")


def add_url(url):
    ET.SubElement(ET.SubElement(sitemap, "url"), "loc").text = url


def annotate(page, url, markdown):
    head = f'''<link rel="canonical" href="{url}">
        <link rel="alternate" type="text/markdown" href="/docs/{markdown}">
        <link rel="help" type="text/plain" href="/llms.txt" title="Koel documentation index">'''
    text = page.read_text()
    page.write_text(text.replace("</head>", head + "\n    </head>", 1))


add_url(SITE + "/")
summary = (BOOK / "src/SUMMARY.md").read_text()
chapters = re.findall(r"\[([^\]]+)\]\(([^)]+\.md)\)", summary)
if not chapters:
    raise ValueError("No chapters found in SUMMARY.md")

for i, (title, path) in enumerate(chapters):
    source = DOCS / path
    markdown = f"{SITE}/docs/{path}"
    # Cloudflare serves chapter.html at /chapter. The first chapter also serves /docs/.
    slug = Path(path).with_suffix("").as_posix() if i else ""
    url = f"{SITE}/docs/{slug}"
    add_url(url)
    annotate(source.with_suffix(".html"), url, path)
    if i == 0:
        annotate(DOCS / "index.html", url, "index.md")
        (DOCS / "index.md").write_text(source.read_text())

    if path.startswith("examples/") and "## Examples" not in index:
        index.extend(["", "## Examples", ""])
    index.append(f"- [{title}]({markdown})")
    # Relative chapter links otherwise break when the book is read at the root.
    body = re.sub(r"\]\(([^)\s]+\.md(?:#[^)]+)?)\)",
                  lambda m: "](" + urljoin(markdown, m[1]) + ")", source.read_text())
    full.append(f"[{title} on the web]({url})\n\n{body.strip()}")

index.append(f"""
## Source

- [Koel repository]({REPO})
- [Rust circuit examples]({REPO}/tree/main/koel/examples)
- [Formal verification harnesses]({REPO}/blob/main/koel/tests/formal.rs)
""")
(BUILD / "llms.txt").write_text("\n".join(index))
(BUILD / "llms-full.txt").write_text("\n\n---\n\n".join(full) + "\n")
ET.indent(sitemap)
ET.ElementTree(sitemap).write(BUILD / "sitemap.xml", encoding="utf-8", xml_declaration=True)
