use koel::prelude::*;

#[koel::module]
fn slices<const LO: usize>(x: Signal<16>, op: Signal<1>) -> Signal<24> {
    let low_is_zero = x.bits(3, 0) == 0;
    let same = x.bits(15, 12) == x.bits(11, 8);
    let nibble: Signal<4> = x.bits(LO + 3, LO);
    let explicit = x.bits::<4>(7, 4);
    let chosen: Signal<5> = select!(op { 0 => x.bits(4, 0), _ => 0 });
    let joined: Signal<16> = cat! { chosen, x.bits(2, 0), nibble, explicit };
    cat! { low_is_zero, same, x.bits(15, 10), joined }
}

#[test]
fn literal_bounds_set_the_width() {
    let c = slices::circuit::<8>();
    let mut dut = Dut::<Icarus>::open(&c).unwrap();
    for x in [0x0000, 0x5530, 0xabcd, 0xffff] {
        dut.set("x", x);
        dut.set("op", 0);
        dut.eval();
        let flags = u64::from(x & 0xf == 0) << 1 | u64::from(x >> 12 == x >> 8 & 0xf);
        let joined = (x & 0x1f) << 11 | (x & 7) << 8 | (x >> 8 & 0xf) << 4 | x >> 4 & 0xf;
        assert_eq!(dut.get("out"), flags << 22 | (x >> 10) << 16 | joined);
    }
}

/// Its `bits` takes an offset and a length, and borrows from `self`.
struct Packed(Vec<u64>);

impl Packed {
    fn bits(&self, offset: usize, len: usize) -> &[u64] {
        &self.0[offset..offset + len]
    }
}

#[koel::module]
fn other_types(a: Signal<8>) -> Signal<8> {
    let parts = [
        a,
        #[cfg(any())]
        a.bits(7, 0),
    ];
    parts[0] + Packed(vec![1, 2, 4, 8]).bits(1, 2).iter().sum::<u64>()
}

#[test]
fn other_bits_methods_are_untouched() {
    let mut dut = Dut::<Icarus>::open(&other_types::circuit()).unwrap();
    dut.set("a", 1);
    dut.eval();
    assert_eq!(dut.get("out"), 7);
}
