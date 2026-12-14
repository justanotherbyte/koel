use koel::hdl::{HDLTransformer, Output, SystemVerilog, Verilog};
use koel::prelude::*;

fn invert(name: &str) -> Circuit {
    Circuit::build(name, || {
        let a: Signal<1> = input("a");
        output("y", !a);
    })
}

#[test]
fn directory_writes_one_file_per_module_and_filelist() {
    let dir = tempfile::tempdir().unwrap();
    let mods = [invert("a"), invert("b"), invert("a")];
    SystemVerilog
        .write(&mods, Output::Directory(dir.path()))
        .unwrap();
    let list = std::fs::read_to_string(dir.path().join("filelist.f")).unwrap();
    assert_eq!(list, "a.sv\nb.sv\n");
    let a = std::fs::read_to_string(dir.path().join("a.sv")).unwrap();
    assert_eq!(a, SystemVerilog.transform(&mods[0]));
}

#[test]
fn file_concatenates_modules() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("all.v");
    Verilog
        .write(&[invert("a"), invert("b")], Output::File(&path))
        .unwrap();
    let text = std::fs::read_to_string(path).unwrap();
    assert_eq!(text.matches("endmodule").count(), 2);
}

#[test]
fn rejects_conflicting_and_unsafe_names() {
    let dir = tempfile::tempdir().unwrap();
    let other = Circuit::build("a", || {
        let a: Signal<2> = input("a");
        output("y", !a);
    });
    let err = Verilog
        .write(&[invert("a"), other], Output::Directory(dir.path()))
        .unwrap_err();
    assert_eq!(err.kind(), std::io::ErrorKind::InvalidInput);
    let err = Verilog
        .write(&[invert("../x")], Output::Directory(dir.path()))
        .unwrap_err();
    assert_eq!(err.kind(), std::io::ErrorKind::InvalidInput);
}
