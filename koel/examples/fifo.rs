//! A 4-entry FIFO with its contract and invariants written as properties.
use koel::formal::props;
use koel::prelude::*;

#[derive(Interface)]
pub struct FifoOut<const W: usize> {
    pub data: Signal<W>,
    pub full: Signal<1>,
    pub empty: Signal<1>,
    pub count: Signal<3>,
}

#[koel::module]
pub fn fifo<const W: usize>(
    clk: Clock,
    rst: Reset,
    push: Signal<1>,
    pop: Signal<1>,
    din: Signal<W>,
) -> FifoOut<W> {
    let spec = RegSpec::new(clk).reset(rst);
    let mem = Mem::<W, 2>::new(clk);
    let wr = Reg::<2>::new(&spec);
    let rd = Reg::<2>::new(&spec);
    let count = Reg::<3>::new(&spec);
    let (w, r, n) = (wr.q(), rd.q(), count.q());
    let full = n.eq(4);
    let empty = n.eq(0);
    let data = mem.read(r);
    mem.write(push, w, din);
    wr.assign(mux(push, w + 1, w));
    rd.assign(mux(pop, r + 1, r));
    count.assign(n + push.zext::<3>() - pop.zext::<3>());

    // The caller's side of the contract, and what the FIFO promises in return.
    let p = props(&spec);
    p.assume("no_push_when_full", !(push & full));
    p.assume("no_pop_when_empty", !(pop & empty));
    p.assert("count_at_most_4", n.le(4));
    p.assert("pointers_match_count", (w - r).eq(n.bits::<2>(1, 0)));
    p.cover("fills_up", full);

    FifoOut {
        data,
        full,
        empty,
        count: n,
    }
}

/// Push three words, pop them in order.
pub fn check() {
    let mut dut = Dut::<Icarus>::open(&fifo::circuit::<8>()).unwrap();
    dut.set("rst", 1);
    dut.step();
    dut.set("rst", 0);
    dut.set("push", 1);
    for v in [0x11u64, 0x22, 0x33] {
        dut.set("din", v);
        dut.step();
    }
    dut.set("push", 0);
    dut.set("pop", 1);
    for v in [0x11u64, 0x22, 0x33] {
        dut.eval();
        assert_eq!(dut.get("data"), v);
        dut.step();
    }
    assert_eq!(dut.get("empty"), 1);
}

#[allow(dead_code)]
fn main() {
    print!("{}", koel::hdl::verilog::emit(&fifo::circuit::<8>()));
    check();
    println!("// simulation passed");
}
