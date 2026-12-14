use koel::prelude::*;

#[koel::module]
fn select(a: Signal<8>) -> Signal<8> {
    if a == 0 { a + 1 } else { a }
}

fn main() {}
