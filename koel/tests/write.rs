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
fn directory_replaces_the_previous_design() {
    let dir = tempfile::tempdir().unwrap();
    let rtl = dir.path().join("rtl");
    let out = Output::Directory(&rtl);
    Verilog.write(&[invert("old")], out).unwrap();
    std::fs::create_dir(rtl.join("nested")).unwrap();
    std::fs::write(rtl.join("nested/stale"), "").unwrap();

    SystemVerilog.write(&[invert("new")], out).unwrap();
    assert!(!rtl.join("old.v").exists());
    assert!(!rtl.join("nested").exists());
    assert!(rtl.join("new.sv").is_file());
    assert_eq!(
        std::fs::read_to_string(rtl.join("filelist.f")).unwrap(),
        "new.sv\n"
    );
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
    let out = Output::Directory(dir.path());
    Verilog.write(&[invert("original")], out).unwrap();
    let other = Circuit::build("a", || {
        let a: Signal<2> = input("a");
        output("y", !a);
    });
    let err = Verilog.write(&[invert("a"), other], out).unwrap_err();
    assert_eq!(err.kind(), std::io::ErrorKind::InvalidInput);
    let err = Verilog
        .write(&[invert("valid"), invert("../x")], out)
        .unwrap_err();
    assert_eq!(err.kind(), std::io::ErrorKind::InvalidInput);
    assert!(dir.path().join("original.v").is_file());
    assert!(!dir.path().join("valid.v").exists());
}

#[cfg(unix)]
#[test]
fn directory_does_not_follow_symlinks() {
    let dir = tempfile::tempdir().unwrap();
    let target = tempfile::tempdir().unwrap();
    let keep = target.path().join("keep");
    std::fs::write(&keep, "").unwrap();
    let link = dir.path().join("link");
    std::os::unix::fs::symlink(target.path(), &link).unwrap();

    let err = Verilog
        .write(&[], Output::Directory(&link.join("")))
        .unwrap_err();
    assert_eq!(err.kind(), std::io::ErrorKind::InvalidInput);
    Verilog.write(&[], Output::Directory(dir.path())).unwrap();
    assert!(!link.exists());
    assert!(keep.exists());
}

#[test]
fn invalid_destination_does_not_create_directories() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("missing");
    let err = Verilog
        .write(&[], Output::Directory(&missing.join("..")))
        .unwrap_err();
    assert_eq!(err.kind(), std::io::ErrorKind::InvalidInput);
    assert!(!missing.exists());
}
