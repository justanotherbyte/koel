use koel::prelude::*;

fn both(a: Signal<1>) -> (Signal<1>, Signal<1>) {
    (a, !a)
}

#[koel::module]
fn wrapper(a: Signal<1>) -> (Signal<1>, Signal<1>) {
    both(a)
}

fn main() {}
