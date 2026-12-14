use koel::prelude::*;

#[derive(Domain)]
struct Slow;

#[koel::module]
fn compare(a: Signal<8>, b: Signal<8, Slow>) -> Signal<1> {
    a < b
}

fn main() {}
