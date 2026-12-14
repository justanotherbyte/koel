use super::HDLTransformer;
use super::verilog::Dialect;
use crate::Circuit;

/// SystemVerilog backend using logic declarations and always_ff blocks.
pub struct SystemVerilog;

impl HDLTransformer for SystemVerilog {
    fn transform(&self, circuit: &Circuit) -> String {
        Dialect {
            net: "logic",
            storage: "logic",
            clocked: "always_ff",
        }
        .emit(circuit)
    }

    fn extension(&self) -> &'static str {
        "sv"
    }
}

/// Emit one SystemVerilog module.
pub fn emit(circuit: &Circuit) -> String {
    SystemVerilog.transform(circuit)
}
