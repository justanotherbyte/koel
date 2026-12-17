//! Signals wider than 64 bits elaborate and emit Verilog that Verilator and Icarus accept.

use std::process::Command;

use koel::hdl::{HDLTransformer, SystemVerilog, Verilog};
use koel::prelude::*;

/// Lint with `verilator -Wall` and parse the Verilog with `iverilog -g2005`.
/// Each tool is skipped if it is not installed.
fn check(c: &Circuit) {
    let found = |tool: &str| match Command::new(tool).arg("-V").output() {
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            eprintln!("{tool} not found, skipping");
            false
        }
        Err(err) => panic!("cannot run {tool}: {err}"),
        Ok(_) => true,
    };
    let dir = tempfile::tempdir().unwrap();
    let backends: [(&str, &dyn HDLTransformer); 2] = [("v", &Verilog), ("sv", &SystemVerilog)];
    for (extension, backend) in backends {
        let file = dir.path().join(format!("{}.{extension}", c.name));
        std::fs::write(&file, backend.transform(c)).unwrap();
        let mut runs = Vec::new();
        if found("verilator") {
            let language = if extension == "v" {
                "1364-2001"
            } else {
                "1800-2017"
            };
            let mut cmd = Command::new("verilator");
            cmd.args(["--lint-only", "--language", language, "-Wall"]);
            runs.push(cmd);
        }
        if extension == "v" && found("iverilog") {
            let mut cmd = Command::new("iverilog");
            cmd.args(["-g2005", "-o"]).arg(dir.path().join("a.out"));
            runs.push(cmd);
        }
        for mut cmd in runs {
            let out = cmd.arg(&file).output().unwrap();
            assert!(
                out.status.success() && out.stderr.is_empty(),
                "{cmd:?}: {}\n{}",
                String::from_utf8_lossy(&out.stderr),
                backend.transform(c)
            );
        }
    }
    dir.close().unwrap();
}

fn verilog(c: &Circuit) -> String {
    koel::hdl::verilog::emit(c)
}

#[test]
fn wide_arithmetic_logic_and_compare() {
    let c = Circuit::build("wide_ops", || {
        let a: Signal<200> = input("a");
        let b: Signal<200> = input("b");
        let sel: Signal<1> = input("sel");
        output("sum", a + b);
        output("diff", a - b);
        output("bitwise", !(a & b) | (a ^ b));
        output("eq", a.eq(b));
        output("lt", a.lt(b));
        output("ge", a.ge(b));
        output("muxed", mux(sel, a, b));
        output("muxed_k", mux(sel, a, 1u128 << 100));
    });
    let v = verilog(&c);
    assert!(v.contains("input wire [199:0] a"), "{v}");
    assert!(v.contains("output wire [199:0] sum"), "{v}");
    assert!(v.contains("200'h10000000000000000000000000"), "{v}");
    check(&c);
}

#[test]
fn wide_concat_select_and_extend() {
    let c = Circuit::build("wide_shape", || {
        let lo: Signal<40> = input("lo");
        let hi: Signal<40> = input("hi");
        let x: Signal<130> = input("x");
        let n: Signal<8> = input("n");
        let w64: Signal<64> = input("w64");
        // Narrow parts make a result over 64 bits.
        let joined: Signal<80> = hi.concat(lo);
        output("joined", joined);
        output("x_hi", x.bits::<66>(129, 64));
        output("x_mid", x.bits::<7>(69, 63));
        output("x_top", x.bit(129));
        output("x_rest", x.bits::<56>(62, 7));
        output("n_z", n.zext::<300>());
        output("n_s", n.sext::<300>());
        output("w_z", w64.zext::<65>());
        output("x_s", x.sext::<512>());
        output("x_same", x.zext::<130>());
    });
    let v = verilog(&c);
    for needle in [
        "= {hi, lo};",
        "x[129:64]",
        "x[69:63]",
        "x[129:129]",
        "{292'd0, n}",
        "{{292{n[7]}}, n}",
        "{1'd0, w64}",
        "{{382{x[129]}}, x}",
    ] {
        assert!(v.contains(needle), "missing `{needle}` in\n{v}");
    }
    check(&c);
}

fn wide_bit_selects() -> Circuit {
    Circuit::build("wide_bit", || {
        let x: Signal<130> = input("x");
        output("narrow", x.bit(input::<3, _, _>("n")));
        output("exact", x.bit(input::<8, _, _>("i")));
        output("wide", x.bit(input::<70, _, _>("w")));
        output("one", x.bit(129).bit(input::<3, _, _>("o")));
    })
}

#[test]
fn wide_bit_by_signal_lints_clean() {
    check(&wide_bit_selects());
}

fn check_wide_bit_selects<S: koel::sim::Simulator>() {
    let mut dut = Dut::<S>::open(&wide_bit_selects()).unwrap();
    // Bits 0, 5, 63, 64 and 129.
    let set = [0, 5, 63, 64, 129];
    dut.set("x", Bits::from_words(&[1 | 1 << 5 | 1 << 63, 1, 2]));
    for i in 0..256u64 {
        dut.set("n", i & 7);
        dut.set("i", i);
        dut.set("w", i);
        dut.set("o", i & 7);
        dut.eval();
        assert_eq!(dut.get("narrow"), set.contains(&(i & 7)) as u64, "{i}");
        assert_eq!(dut.get("exact"), set.contains(&i) as u64, "{i}");
        assert_eq!(dut.get("wide"), set.contains(&i) as u64, "{i}");
        assert_eq!(dut.get("one"), (i & 7 == 0) as u64, "{i}");
    }
    // The low bits of this index are 0, so dropping the high ones would read `x[0]`.
    dut.set("w", Bits::from_words(&[0, 1]));
    dut.eval();
    assert_eq!(dut.get("wide"), 0);
}

#[test]
fn wide_bit_by_signal_on_icarus() {
    check_wide_bit_selects::<Icarus>();
}

#[test]
fn wide_bit_by_signal_on_verilator() {
    check_wide_bit_selects::<Verilator>();
}

#[test]
fn wide_registers() {
    let c = Circuit::build("wide_regs", || {
        let spec = RegSpec::new(input("clk")).reset(input("rst"));
        let en: Signal<1> = input("en");
        let d: Signal<256> = input("d");
        let q = reg(&spec, d).reset_to(Bits::from_hex("dead_beef").zext(256));
        let count = reg_fb(&spec, |s: Signal<256>| s + 1)
            .enable(en)
            .reset_to(Bits::ones(256));
        let r = Reg::<100>::new(&spec).reset_to(Bits::from(1u128 << 99));
        let rq = r.q();
        r.assign(rq ^ d.bits::<100>(99, 0));
        output("q", q);
        output("count", count);
        output("r", rq);
    });
    let v = verilog(&c);
    assert!(v.contains("<= 256'd3735928559"), "{v}");
    assert!(v.contains(&format!("<= 256'h{}", "f".repeat(64))), "{v}");
    assert!(v.contains("<= 100'h8000000000000000000000000"), "{v}");
    assert!(v.contains("output wire [99:0] r"), "{v}");
    check(&c);
}

#[test]
fn wide_memory_words() {
    let c = Circuit::build("wide_mem", || {
        let m = Mem::<300, 4>::new(input("clk"));
        let spec = RegSpec::new(input("clk2"));
        let rd = m.reader();
        let a = m.read(input("ra"));
        let s = rd.read_sync(&spec, input("rs"));
        m.write(input("we"), input("wa"), input("wd"));
        output("a", a);
        output("s", s);
    });
    let v = verilog(&c);
    assert!(v.contains("reg [299:0] ") && v.contains(" [0:15];"), "{v}");
    check(&c);
}

#[derive(Bundle)]
struct Wide<D> {
    key: Signal<128, D>,
    value: Signal<300, D>,
    flag: Signal<1, D>,
}

#[test]
fn wide_bundles() {
    let c = Circuit::build("wide_bundle", || {
        let spec = RegSpec::new(input("clk"));
        let sel: Signal<1> = input("sel");
        let a = Wide::<Sys> {
            key: input("ka"),
            value: input("va"),
            flag: input("fa"),
        };
        let b = Wide::<Sys> {
            key: input("kb"),
            value: input("vb"),
            flag: input("fb"),
        };
        let m: Wide<Sys> = reg(&spec, mux(sel, a, b));
        output("key", m.key);
        output("value", m.value);
        output("flag", m.flag);
    });
    let v = verilog(&c);
    assert!(v.contains("output wire [299:0] value"), "{v}");
    check(&c);
}

#[koel::module]
fn wide_compare(a: Signal<128>, b: Signal<128>) -> (Signal<1>, Signal<1>, Signal<1>, Signal<1>) {
    let same = a == b;
    let small = a < 5;
    let big = 3 < a;
    let top = a >= 0xffff_0000_0000_0000_0000_0000_0000_0000_u128;
    (same, small, big, top)
}

#[test]
fn wide_comparisons_from_module() {
    let c = wide_compare::circuit();
    let v = verilog(&c);
    assert!(v.contains("128'd5"), "{v}");
    assert!(v.contains("128'd3"), "{v}");
    assert!(v.contains("128'hffff0000000000000000000000000000"), "{v}");
    check(&c);
}

#[test]
fn constant_edges() {
    let c = Circuit::build("wide_consts", || {
        let zero: Signal<512> = constant(0);
        let full: Signal<512> = constant(Bits::ones(512));
        let exact: Signal<65> = constant(Bits::ones(65));
        let lit: Signal<128> = constant(u128::MAX);
        let a: Signal<512> = input("a");
        let b: Signal<65> = input("b");
        let d: Signal<128> = input("d");
        output("x", (a ^ full) | zero);
        output("y", b + exact);
        output("z", d & lit);
        assert!(Signal::<64>::try_from(u128::from(u64::MAX)).is_ok());
    });
    let v = verilog(&c);
    assert!(v.contains("512'd0"), "{v}");
    assert!(v.contains(&format!("512'h{}", "f".repeat(128))), "{v}");
    assert!(v.contains("65'h1ffffffffffffffff"), "{v}");
    assert!(v.contains(&format!("128'h{}", "f".repeat(32))), "{v}");
    check(&c);
}

#[test]
fn one_bit_too_wide_is_an_error() {
    Circuit::build("t", || {
        let err = Signal::<64>::try_from(1u128 << 64).unwrap_err();
        assert_eq!(
            err.to_string(),
            "constant 18446744073709551616 does not fit in 64 unsigned bits"
        );
        let err = Signal::<65>::try_from(Bits::ones(66)).unwrap_err();
        assert_eq!(
            err.to_string(),
            "constant 0x3ffffffffffffffff does not fit in 65 unsigned bits"
        );
        assert!(Signal::<512>::try_from(-1i128).is_err());
    });
}

#[test]
#[should_panic(expected = "koel: constant 0x3ffffffffffffffff does not fit in 65 unsigned bits")]
fn constant_too_wide_panics() {
    Circuit::build("t", || {
        let _: Signal<65> = constant(Bits::ones(66));
    });
}

#[test]
#[should_panic(
    expected = "reset value 0x1ffffffffffffffff needs 65 bits, more than the register's 64"
)]
fn reset_value_too_wide_panics() {
    Circuit::build("t", || {
        let spec = RegSpec::new(input("clk")).reset(input("rst"));
        let q: Signal<64> = reg(&spec, input("d")).reset_to(Bits::ones(65));
        output("q", q);
    });
}
