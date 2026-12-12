# koel

<!-- impeccable product v1. Inferred from the brief and the code without an interview; assumptions are marked. -->

## Product
koel is a Rust eDSL for hardware. A Rust function on `Signal<W>` values builds a circuit graph; koel checks it, then prints Verilog-2001 or steps it in a cycle-based simulator (`Dut`, the device under test). Alpha: the API breaks every release.

## Audience (assumed)
Rust programmers who build for FPGAs, and hardware students who know Verilog and want Rust's types and tests. Viswa (author) works on FPGA and avionics hardware.

## Brand
- Logo: a cream plug that is also a koel's head, with the bird's red eye. Colours from the logo: ink `#0e1116`, cream `#f2eee6`, eye red `#e5432e`.
- Related sites: viswa.space (flat, zinc, monospace) and crosswind.viswa.space (MkDocs Material). koel gets its own look; it does not copy either.

## Surfaces
- `book/landing/`: landing page (Persuade).
- `book/src/`: the mdbook (Read).

## Constraints
- Never claim features koel lacks (no multi-clock simulation, widths are 1..=64, single Verilog module per circuit).
- Do not invent users, benchmarks or a crates.io release.
