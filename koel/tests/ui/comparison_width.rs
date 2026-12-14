use koel::prelude::*;

#[koel::module]
fn compare(a: Signal<8>, b: Signal<4>) -> Signal<1> {
    a == b
}

fn main() {}
