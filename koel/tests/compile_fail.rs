//! Mistakes that must not compile. Expected errors live in tests/ui/*.stderr.
#[test]
fn ui() {
    trybuild::TestCases::new().compile_fail("tests/ui/*.rs");
}
