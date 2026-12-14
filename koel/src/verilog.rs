impl crate::Circuit {
    pub fn to_verilog(&self) -> String { crate::hdl::verilog::emit(self) }
}
