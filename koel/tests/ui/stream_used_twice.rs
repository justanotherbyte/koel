use koel::prelude::*;

fn consume<D: Domain>(_s: Stream<8, D>) {}

fn main() {
    Circuit::build("t", || {
        let bytes = Stream::<8, Sys> { valid: input("v"), data: input("d") };
        consume(bytes);
        consume(bytes);
    });
}
