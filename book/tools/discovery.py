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

> Koel is a hardware description language (HDL) embedded in Rust for RTL design, simulation, formal verification and Verilog or SystemVerilog generation.

Rust functions describe logic. `Signal<W, D>` encodes bit width and clock domain. Rust checks width and domain compatibility at compile time, and ownership prevents multiple drivers on a wire. Koel checks for combinational loops during elaboration.

Developers and coding agents can write assertions in Rust and run formal checks with Cargo. Koel generates a BTOR2 model for rIC3, which can prove a property under the stated assumptions or return a counterexample trace.

The API is in alpha. The book is incomplete. Consult the source and tests for current behavior.

## Start here

- [Koel homepage]({SITE}/)
- [Quick start]({SITE}/index.md): Build an adder, extend signal widths and run a FIFO proof.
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

    if path.startswith("examples/") and "## Cookbook" not in index:
        index.extend(["", "## Cookbook", ""])
    index.append(f"- [{title}]({markdown})")
    # Relative chapter links otherwise break when the book is read at the root.
    body = re.sub(r"\]\(([^)\s]+\.md(?:#[^)]+)?)\)",
                  lambda m: "](" + urljoin(markdown, m[1]) + ")", source.read_text())
    full.append(f"[{title} on the web]({url})\n\n{body.strip()}")

index.append(f"""
## Source

- [Koel repository]({REPO})
- [Rust circuit examples]({REPO}/tree/main/koel/examples)
- [FIFO properties]({REPO}/blob/main/koel/examples/fifo.rs): Assertions, assumptions and a cover point for a four-entry FIFO.
- [Formal verification harnesses]({REPO}/blob/main/koel/tests/formal.rs): Proofs, bounded model checking and coverage with rIC3.
- [Compile-time errors]({REPO}/blob/main/koel/src/compile_fail.rs): Examples of operations rejected by Rust's type system.
""")
(BUILD / "llms.txt").write_text("\n".join(index))
(BUILD / "llms-full.txt").write_text("\n\n---\n\n".join(full) + "\n")
ET.indent(sitemap)
ET.ElementTree(sitemap).write(BUILD / "sitemap.xml", encoding="utf-8", xml_declaration=True)
