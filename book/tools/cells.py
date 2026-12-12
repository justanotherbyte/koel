"""Faint schematic used as background shapes on the landing page: flip-flops,
gates and a mux wired with Manhattan routes, junction dots and a clock net."""
import pathlib

W, H = 560, 420
dff = lambda x, y: (f'<rect x="{x}" y="{y}" width="64" height="84"/>'
                    f'<path d="M{x + 24} {y + 84}L{x + 32} {y + 74}L{x + 40} {y + 84}"/>')
AND = '<path d="M200 40H222A30 30 0 0 1 222 100H200Z"/>'
OR = '<path d="M198 160Q214 190 198 220Q240 220 262 190Q240 160 198 160Z"/>'
XOR = '<path d="M198 290Q214 320 198 350Q240 350 262 320Q240 290 198 290ZM190 290Q206 320 190 350"/>'
MUX = '<path d="M330 96L372 116V184L330 204Z"/>'
NOT = '<path d="M330 304L364 320L330 336Z"/><circle cx="369" cy="320" r="5"/>'
wires = ("M0 72H40M104 72H150V56H204M150 72V176H206"          # A.q fans out to AND and OR
         "M252 70H296V120H330M262 190H304V180H330"              # gates into the mux
         "M372 150H440M504 150H560"                             # mux into B, B.q leaves
         "M530 150V380H170V334H205M0 292H40M104 292H160V306H205"  # feedback and C.q into XOR
         "M204 84H180V120M262 320H330M374 320H400V240H351V204"   # XOR -> NOT -> mux select
         "M0 400H560M72 134V150H20V400M72 354V400M472 202V400")  # clock net
dots = [(150, 72), (530, 150), (20, 400), (72, 400), (472, 400)]
vias = [(8, 72), (8, 292), (552, 150), (180, 124)]
def render(line, fill, accent):
    return f'''<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {W} {H}" width="{W}" height="{H}">
<g fill="none" stroke="{line}" stroke-width="1.4" stroke-linejoin="round">
<path d="{wires}"/>{dff(40, 50)}{dff(440, 118)}{dff(40, 270)}{AND}{OR}{NOT}
{"".join(f'<circle cx="{x}" cy="{y}" r="3.5"/>' for x, y in vias)}
</g>
<g fill="{line}">{"".join(f'<circle cx="{x}" cy="{y}" r="3"/>' for x, y in dots)}</g>
<g fill="{fill}" stroke="{line}" stroke-width="1.4">{MUX}</g>
<g fill="none" stroke="{accent}" stroke-width="1.5">{XOR}</g>
</svg>
'''
out = pathlib.Path(__file__).parent.parent / "landing"
(out / "cells.svg").write_text(render("#d8cfe4", "#f1ebf7", "#e0aba3"))
(out / "cells-dark.svg").write_text(render("#353b48", "#29253a", "#6a3830"))
