use koel::prelude::*;

#[koel::module]
fn half_adder(a: Signal<1>, b: Signal<1>) -> (Signal<1>, Signal<1>) {
    let carry = a & b;
    (a ^ b, carry)
}

fn main() {}
