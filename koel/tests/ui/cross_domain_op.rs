use koel::prelude::*;

#[derive(Domain)]
struct Eth;

fn main() {
    Circuit::build("t", || {
        let rx_valid: Signal<1, Eth> = input("rx_valid");
        let en: Signal<1, Sys> = input("en");
        let _bad = rx_valid & en;
    });
}
