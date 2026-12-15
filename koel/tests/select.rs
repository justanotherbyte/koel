//! `select!` simulated against a Rust lookup, plus the mux tree it builds.
use koel::ir::Op;
use koel::prelude::*;
use proptest::prelude::*;

fn mux_count(c: &Circuit) -> usize {
    c.order
        .iter()
        .filter(|&&id| c.node(id).op == Op::Mux)
        .count()
}

/// Every 3-bit key listed, so no default.
fn full() -> Circuit {
    Circuit::build("full", || {
        let op: Signal<3> = input("op");
        let a: Signal<8> = input("a");
        let b: Signal<8> = input("b");
        let y: Signal<8> = select!(op {
            0b000 => a + b,
            0b001 => a - b,
            0b010 => a & b,
            0b011 => a | b,
            0b100 => a ^ b,
            0b101 => !a,
            0b110 => 0x5a,
            0b111 => a,
        });
        output("y", y);
    })
}

/// Two keys of 16 and a default. Key 9 is a const, not a literal.
fn sparse() -> Circuit {
    const NINE: u8 = 9;
    Circuit::build("sparse", || {
        let op: Signal<4> = input("op");
        let a: Signal<8> = input("a");
        output("y", select!(op { 3 => a, NINE => a + 1, _ => 0 }));
    })
}

proptest! {
    #[test]
    fn full_select_matches_lookup(op in 0u64..8, a in 0u64..256, b in 0u64..256) {
        let mut dut = Dut::<Icarus>::open(&full()).unwrap();
        dut.set("op", op);
        dut.set("a", a);
        dut.set("b", b);
        dut.eval();
        let expected = [a + b, a.wrapping_sub(b), a & b, a | b, a ^ b, !a, 0x5a, a][op as usize] & 0xff;
        prop_assert_eq!(dut.get("y").to_u64(), expected);
    }
}

#[test]
fn sparse_select_falls_back_to_default() {
    let mut dut = Dut::<Icarus>::open(&sparse()).unwrap();
    dut.set("a", 40);
    for op in 0..16 {
        dut.set("op", op);
        dut.eval();
        let expected = match op {
            3 => 40,
            9 => 41,
            _ => 0,
        };
        assert_eq!(dut.get("y").to_u64(), expected, "op = {op}");
    }
}

#[test]
fn tree_has_one_mux_per_split() {
    // 8 different values: a full binary tree of 7 muxes.
    assert_eq!(mux_count(&full()), 7);
    // Keys 3 (0011) and 9 (1001) differ at bit 3; below that, each side is
    // one key against the default, 3 muxes deep. 1 + 3 + 3.
    assert_eq!(mux_count(&sparse()), 7);
    // Every arm is the same node, so no mux is needed.
    let c = Circuit::build("same", || {
        let op: Signal<2> = input("op");
        let a: Signal<8> = input("a");
        output("y", select!(op { 0 => a, 1 => a, _ => a }));
    });
    assert_eq!(mux_count(&c), 0);
}

#[test]
fn select_muxes_bundles_field_by_field() {
    #[derive(Bundle)]
    struct Pair {
        x: Signal<8>,
        y: Signal<8>,
    }

    let c = Circuit::build("t", || {
        let op: Signal<1> = input("op");
        let a: Signal<8> = input("a");
        let p = select!(op {
            0 => Pair { x: a, y: a + 1 },
            1 => Pair { x: a + 2, y: a + 3 },
        });
        output("x", p.x);
        output("y", p.y);
    });
    let mut dut = Dut::<Icarus>::open(&c).unwrap();
    dut.set("a", 10);
    for (op, expected) in [(0, [10, 11]), (1, [12, 13])] {
        dut.set("op", op);
        dut.eval();
        assert_eq!(["x", "y"].map(|n| dut.get(n).to_u64()), expected);
    }
}

#[test]
#[should_panic(expected = "has 2 arms but needs one per value")]
fn missing_key_without_default_panics() {
    Circuit::build("t", || {
        let op: Signal<2> = input("op");
        let a: Signal<8> = input("a");
        output("y", select!(op { 0 => a, 1 => a + 1 }));
    });
}

#[test]
#[should_panic(expected = "select key 1 is listed twice")]
fn builder_rejects_duplicate_keys() {
    // `select!` catches this at compile time; the builder only at elaboration.
    Circuit::build("t", || {
        let op: Signal<2> = input("op");
        let a: Signal<8> = input("a");
        let y: Signal<8> = koel::select(op).on::<1>(a).on::<1>(a + 1).otherwise(0);
        output("y", y);
    });
}
