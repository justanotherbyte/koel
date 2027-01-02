//! `when!` picks the first true condition and matches nested `mux`.
use koel::hdl::verilog::emit;
use koel::prelude::*;

#[derive(Enum)]
enum State {
    Idle,
    Busy,
    Done,
}

#[derive(Bundle)]
struct Pair {
    x: Signal<8>,
    y: Signal<8>,
}

#[test]
fn emits_the_same_verilog_as_nested_mux() {
    let build = |f: fn([Signal<1>; 3], Signal<8>) -> Signal<8>| {
        emit(&Circuit::build("t", || {
            let conds = [input("a"), input("b"), input("c")];
            output("y", f(conds, input("x")));
        }))
    };
    assert_eq!(
        build(|[a, b, c], x| when! { a => 0, b | c => x + 1, c => x - 1, _ => x }),
        build(|[a, b, c], x| mux(a, 0, mux(b | c, x + 1, mux(c, x - 1, x)))),
    );
}

#[test]
fn first_true_condition_wins_for_every_kind_of_value() {
    let c = Circuit::build("t", || {
        let (a, b) = (input("a"), input("b"));
        let x: Signal<8> = input("x");
        // All integers or all variants: one type on the result is enough.
        let ints: Signal<8> = when! { a => 1, b => 2, _ => 3 };
        let state: Signal<{ State::WIDTH }> = when! {
            a => State::Done,
            b => State::Busy,
            _ => State::Idle,
        };
        let pair = when! {
            a => Pair { x, y: ints },
            b => Pair { x: ints, y: x },
            _ => Pair { x, y: x },
        };
        // One signal arm, in any position, types the rest. `when!` nests.
        output("first", when! { a => x, b => 1, _ => 2 });
        output(
            "last",
            when! { a => 1, b => when! { a => 9, _ => 2 }, _ => x },
        );
        output("ints", ints);
        output("state", state);
        output("pair_x", pair.x);
        output("pair_y", pair.y);
    });
    let mut dut = Dut::<Icarus>::open(&c).unwrap();
    dut.set("x", 40);
    for (a, b, expected) in [
        (0, 0, [2, 40, 3, 0, 40, 40]),
        (0, 1, [1, 2, 2, 1, 2, 40]),
        (1, 0, [40, 1, 1, 2, 40, 1]),
        (1, 1, [40, 1, 1, 2, 40, 1]),
    ] {
        dut.set("a", a);
        dut.set("b", b);
        dut.eval();
        let got = ["first", "last", "ints", "state", "pair_x", "pair_y"];
        assert_eq!(got.map(|n| dut.get(n).to_u64()), expected, "a={a} b={b}");
    }
}
