use koel::prelude::*;

fn main() {
    Circuit::build("t", || {
        let pin: Signal<1, Async> = input("pin");
        let _bad = !pin;
    });
}
