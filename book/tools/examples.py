"""Render the landing page's example carousel from koel/examples and their Verilog snapshots.

Splices the slides into landing/index.html between <!-- examples --> markers.
Run after changing an example: python3 book/tools/examples.py
"""
import html, pathlib, re

ROOT = pathlib.Path(__file__).resolve().parents[2]
PAGE = ROOT / "book/landing/index.html"

DIAGRAMS = {
    "adder": ("Block diagram: 4-bit inputs a and b feed an adder; it outputs a 4-bit sum and a 1-bit carry.", """
  <g class="w-red" marker-end="url(#ah)"><path d="M70 52H178"/><path d="M70 118H178"/><path d="M290 66H420"/><path d="M290 104H420"/></g>
  <path class="regbox" d="M180 20L290 52V118L180 150V100L204 85L180 70Z"/>
  <text class="lbl" x="0" y="58">a</text><text class="lbl" x="0" y="124">b</text>
  <text class="lbl" x="432" y="72">sum</text><text class="lbl" x="432" y="110">carry</text>
  <text class="lbl strong" x="248" y="95" text-anchor="middle" style="font-size: 28px">+</text>
  <text class="tag" x="124" y="42" text-anchor="middle">4 bit</text><text class="tag" x="356" y="56" text-anchor="middle">4 bit</text><text class="tag" x="356" y="132" text-anchor="middle">1 bit</text>"""),
    "counter": ("Block diagram: an 8-bit register clocked by clk drives count, and count plus one feeds back into the register.", """
  <g class="w-red" marker-end="url(#ah)"><path d="M52 34H128"/><path d="M320 44H438"/><path d="M392 44V130H264"/><path d="M218 130H100V58H128"/></g>
  <rect class="regbox" x="130" y="18" width="190" height="52"/>
  <path class="w-red" d="M130 26L148 34L130 42"/>
  <circle class="bubble" cx="241" cy="130" r="23"/>
  <text class="lbl" x="0" y="40">clk</text><text class="lbl" x="452" y="50">count</text>
  <text class="lbl strong" x="225" y="50" text-anchor="middle">Reg × 8</text>
  <text class="lbl strong" x="241" y="136" text-anchor="middle">+1</text>
  <text class="tag" x="378" y="30" text-anchor="middle">8 bit</text>"""),
    "memory": ("Block diagram: wdata fans out to four 8-bit words, and a mux selected by raddr picks one as rdata.", """
  <path class="w-red" d="M84 85H104M104 24V146"/>
  <g class="w-red" marker-end="url(#ah)"><path d="M104 24H138"/><path d="M104 64H138"/><path d="M104 106H138"/><path d="M104 146H138"/><path d="M380 85H438"/></g>
  <g class="w-red"><path d="M260 24H318"/><path d="M260 64H318"/><path d="M260 106H318"/><path d="M260 146H318"/></g>
  <g class="regbox"><rect x="140" y="10" width="120" height="28"/><rect x="140" y="50" width="120" height="28"/><rect x="140" y="92" width="120" height="28"/><rect x="140" y="132" width="120" height="28"/></g>
  <path class="regbox" d="M320 4L378 30V140L320 166Z"/>
  <g class="lbl small"><text x="200" y="30" text-anchor="middle">mem_0</text><text x="200" y="70" text-anchor="middle">mem_1</text><text x="200" y="112" text-anchor="middle">mem_2</text><text x="200" y="152" text-anchor="middle">mem_3</text></g>
  <text class="lbl" x="0" y="91">wdata</text><text class="lbl" x="452" y="91">rdata</text>
  <text class="tag" x="349" y="190" text-anchor="middle">raddr</text><path class="w-red" d="M349 172V154"/>"""),
    "fsm": ("State diagram: red moves to green on go, green to yellow, yellow back to red; red holds while go is low.", """
  <g class="w-red" marker-end="url(#ah)"><path d="M112 58Q175 18 236 58"/><path d="M296 85H394"/><path d="M406 110Q260 196 114 110"/><path d="M60 64C30 4 110 -6 98 52"/></g>
  <g class="bubble"><circle cx="86" cy="85" r="34"/><circle cx="262" cy="85" r="34"/><circle cx="430" cy="85" r="34"/></g>
  <g class="lbl strong small"><text x="86" y="90" text-anchor="middle">red</text><text x="262" y="91" text-anchor="middle">green</text><text x="430" y="91" text-anchor="middle">yellow</text></g>
  <text class="tag" x="175" y="26" text-anchor="middle">go</text><text class="tag" x="14" y="16">!go</text>"""),
    "systolic": ("Block diagram: a 2 by 2 grid of processing elements; a0 and a1 enter from the left, b0 and b1 from the top, and operands move right and down each clock.", """
  <g class="w-red" marker-end="url(#ah)"><path d="M215 18V32"/><path d="M335 18V32"/><path d="M134 56H178"/><path d="M134 138H178"/><path d="M250 56H298"/><path d="M250 138H298"/><path d="M215 78V114"/><path d="M335 78V114"/></g>
  <g class="regbox"><rect x="180" y="34" width="70" height="44"/><rect x="300" y="34" width="70" height="44"/><rect x="180" y="116" width="70" height="44"/><rect x="300" y="116" width="70" height="44"/></g>
  <g class="lbl strong"><text x="215" y="62" text-anchor="middle">PE</text><text x="335" y="62" text-anchor="middle">PE</text><text x="215" y="144" text-anchor="middle">PE</text><text x="335" y="144" text-anchor="middle">PE</text></g>
  <g class="lbl"><text x="96" y="62">a0</text><text x="96" y="144">a1</text><text x="203" y="12">b0</text><text x="323" y="12">b1</text></g>
  <text class="tag" x="400" y="103">acc += a × b</text>"""),
}

SLIDES = [
    ("adder", "Adder", "A 4-bit adder in Rust", "Widen both inputs to 5 bits, add, then split the result into a 4-bit sum and a carry."),
    ("counter", "8-bit counter", "An 8-bit counter in Rust", "Compare the koel module with its generated Verilog."),
    ("memory", "Memory", "A 4-word memory in Rust", "Read any of four 8-bit words combinationally and write one word on each enabled rising edge."),
    ("fsm", "FSM", "A traffic-light FSM in Rust", "Red until <code>go</code>, then green for one cycle, yellow for one, and back to red."),
    ("systolic", "Systolic array", "A 2×2 systolic array in Rust", "Each cell multiplies with a shift-and-add loop that Rust unrolls, then accumulates."),
]

RS_KW = r"\b(pub|fn|enum|let|mut|const|for|in|use|impl|return|as)\b"
RS_TY = r"\b(Signal|Clock|Reset|RegSpec|Reg|Wire|Mem|Vec|u64|usize)\b"
V_KW = r"\b(module|endmodule|input|output|wire|reg|assign|always|posedge|begin|end|if|else)\b"


def paint(line, kw, ty=None):
    if line.lstrip().startswith("#["):
        return f'<span class="cm">{html.escape(line)}</span>'
    code, sep, cm = line.partition("//")
    out = re.sub(kw, r'<span class="kw">\1</span>', html.escape(code))
    if ty:
        out = re.sub(ty, r'<span class="ty">\1</span>', out)
    if sep:
        out += f'<span class="cm">{html.escape(sep + cm)}</span>'
    return out


def rust(name):
    src = (ROOT / f"koel/examples/{name}.rs").read_text()
    body = src.split("use koel::prelude::*;\n\n", 1)[1]
    body = re.split(r"\n\n///[^\n]*\npub fn check", body)[0]
    return [paint(l, RS_KW, RS_TY) for l in body.splitlines()]


def verilog(name):
    snap = (ROOT / f"koel/tests/snapshots/examples__{name}_verilog.snap").read_text()
    body = snap.split("---\n", 2)[2].rstrip("\n")
    return [paint(l, V_KW) for l in body.splitlines()]


def panel(file, lang, lines):
    nums = "\n".join(str(i) for i in range(1, len(lines) + 1))
    code = "\n".join(lines)
    return (f'<figure><figcaption>{file} <span>{lang}</span></figcaption>'
            f'<div class="code" tabindex="0" aria-label="{file}"><pre class="ln" aria-hidden="true">{nums}</pre>'
            f'<pre><code>{code}</code></pre></div></figure>')


def slide(i, key, _tab, title, desc):
    label, body = DIAGRAMS[key]
    defs = ('<defs><marker id="ah" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="8" markerHeight="8" orient="auto">'
            '<path d="M0 0L10 5L0 10" fill="none" style="stroke: var(--wire)" stroke-width="1.6"/></marker></defs>') if i == 0 else ""
    return f'''<div class="slide" id="ex-{key}" role="group" aria-roledescription="slide" aria-label="{i + 1} of {len(SLIDES)}: {title}"{' inert' if i else ''}>
      <div class="ex-head">
        <div>
          <h2>{title}</h2>
          <p>{desc}</p>
        </div>
        <svg class="block" viewBox="0 0 520 170" role="img" aria-label="{label}">{defs}{body}
        </svg>
      </div>
      <div class="pair">
        {panel(f"{key}.rs", "Rust", rust(key))}
        {panel(f"{key}.v", "Verilog-2001", verilog(key))}
      </div>
    </div>'''


tabs = "\n".join(
    f'<button type="button" class="tab" aria-controls="ex-{k}"{" aria-current=\"true\"" if i == 0 else ""}>{t}</button>'
    for i, (k, t, _, _) in enumerate(SLIDES))
block = f'''<!-- examples -->
  <section class="wrap example" aria-roledescription="carousel" aria-label="Examples">
    <div class="ex-bar">
      <div class="tabs">{tabs}</div>
      <div class="arrows">
        <button type="button" class="arrow" data-step="-1" aria-label="Previous example"><svg viewBox="0 0 20 20" aria-hidden="true"><path d="M12 4 6 10l6 6"/></svg></button>
        <button type="button" class="arrow" data-step="1" aria-label="Next example"><svg viewBox="0 0 20 20" aria-hidden="true"><path d="m8 4 6 6-6 6"/></svg></button>
      </div>
    </div>
    <div class="track">
    {chr(10).join(slide(i, *s) for i, s in enumerate(SLIDES))}
    </div>
  </section>
  <!-- /examples -->'''

page = PAGE.read_text()
page, n = re.subn(r"<!-- examples -->.*?<!-- /examples -->", lambda _: block, page, flags=re.S)
assert n == 1, "examples markers missing"
PAGE.write_text(page)
