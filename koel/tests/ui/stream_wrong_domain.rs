use koel::prelude::*;

#[derive(Domain)]
struct Slow;

fn consume<D: Domain>(_spec: &RegSpec<D>, _s: Stream<8, D>) {}

fn main() {
    Circuit::build("t", || {
        let slow: RegSpec<Slow> = RegSpec::new(input("slow_clk"));
        let bytes = Stream::<8, Sys> { valid: input("v"), data: input("d") };
        consume(&slow, bytes);
    });
}
