use koel::prelude::*;

fn main() {
    let mem = Mem::<8, 4>::new(input("clk"));
    mem.write(input("we"), input("addr"), input("data"));
    mem.write(input("we2"), input("addr2"), input("data2"));
}
