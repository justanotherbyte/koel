use koel::prelude::*;

#[koel::module]
fn pick<const SWAP: bool>(a: Signal<1>, b: Signal<1>) -> (Signal<1>, Signal<1>) {
    let x = a;
    let y = b;
    if SWAP {
        return (y, x);
    }
    (x, y)
}

fn main() {}
