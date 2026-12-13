use koel::prelude::*;

#[derive(Domain)]
struct Eth;

#[derive(Bundle)]
struct State<D> {
    count: Signal<8, D>,
}

fn main() {
    Circuit::build("t", || {
        let sys: RegSpec<Sys> = RegSpec::new(input("clk"));
        let _s = reg_fb(&sys, |s: State<Eth>| s);
    });
}
