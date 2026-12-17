//! `KOEL_VCD=1` makes `#[koel::test]` write `sim_build/<module path>/<test>/dump.vcd`.
use koel::prelude::*;
use std::process::Command;

#[koel::module]
fn invert(a: Signal<1>) -> Signal<1> {
    !a
}

mod waves {
    use koel::prelude::*;

    #[koel::test(super::invert)]
    fn traced(dut: &mut Dut<Icarus>) {
        dut.set("a", 0);
        dut.eval();
    }
}

/// Runs `traced` in a child test process in a temp directory, so neither the
/// variable nor `sim_build` touches this process or the crate.
#[test]
fn koel_vcd_writes_one_folder_per_test() {
    let dir = tempfile::tempdir().unwrap();
    let status = Command::new(std::env::current_exe().unwrap())
        .args(["waves::traced", "--exact", "--quiet"])
        .current_dir(dir.path())
        .env("KOEL_VCD", "1")
        .status()
        .unwrap();
    assert!(status.success());
    let path = dir
        .path()
        .join("sim_build/sim_koel_vcd/waves/traced/dump.vcd");
    let vcd = std::fs::read_to_string(&path).unwrap();
    assert!(vcd.contains("$enddefinitions"), "{vcd}");
}
