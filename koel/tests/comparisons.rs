use koel::prelude::*;

#[derive(Domain)]
struct Slow;
type Bit = Signal<1, Slow>;

#[koel::module]
fn compare(a: Signal<4, Slow>, b: Signal<4, Slow>) -> (Bit, Bit, Bit, Bit, Bit, Bit) {
    let equal = a == b;
    let different = a != b;
    let less = a < b;
    let at_most = a <= b;
    let greater = a > b;
    let at_least = a >= b;
    (equal, different, less, at_most, greater, at_least)
}

#[test]
fn all_unsigned_comparisons() {
    let c = compare::circuit();
    let mut dut = Dut::<Icarus>::open(&c).unwrap();
    for a in 0..16 {
        for b in 0..16 {
            dut.set("a", a);
            dut.set("b", b);
            dut.eval();
            for (name, expected) in [
                ("equal", a == b),
                ("different", a != b),
                ("less", a < b),
                ("at_most", a <= b),
                ("greater", a > b),
                ("at_least", a >= b),
            ] {
                assert_eq!(dut.get(name), u64::from(expected), "{a} {name} {b}");
            }
        }
    }
}

#[koel::module]
fn window<const N: usize>(x: Signal<8>) -> Signal<1> {
    let label = String::from("hello");
    let matches = label == "hello";
    assert!(matches);
    let len = label.len();
    let short = len < 10;
    assert!(short);
    let unordered = f32::NAN <= 0.0;
    assert!(!unordered);
    let small = const { N < 8 };
    let flags = [small; (1 < 2) as usize];
    assert_eq!(flags, [small]);
    let limit = if N < 8 { 8 } else { 20 };
    assert_eq!(small, limit == 8);
    let hit = (3 <= x) & (x < limit);
    hit & (x != 5) & (255u8 > x) & (0 == (x & 1))
}

#[test]
fn literals_on_either_side_and_rust_values() {
    for (c, limit) in [(window::circuit::<4>(), 8), (window::circuit::<8>(), 20)] {
        assert!(c.nodes.iter().any(|n| n.name.as_deref() == Some("hit")));
        let mut dut = Dut::<Icarus>::open(&c).unwrap();
        for x in 0..=255 {
            dut.set("x", x);
            dut.eval();
            assert_eq!(
                dut.get("out"),
                u64::from((3..limit).contains(&x) && x % 2 == 0)
            );
        }
    }
}

#[koel::module]
fn ordered(x: Signal<8>) -> Signal<1> {
    let mut calls = Vec::new();
    let mut record = |n: u8| {
        calls.push(n);
        x + n
    };
    let result = record(1) > record(2);
    assert_eq!(calls, [1, 2]);
    result
}

#[test]
fn operands_run_once_in_source_order() {
    ordered::circuit();
}
