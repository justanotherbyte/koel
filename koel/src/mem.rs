use crate::domain::{Domain, Sys};
use crate::ir::{Op, Raw, with_builder};
use crate::reg::{Clock, RegSpec, reg};
use crate::signal::{Signal, node};
use std::marker::PhantomData;
use std::path::Path;

/// Memory with 2^A words of W bits, unlimited reads and one synchronous write.
///
/// Call [`reader`](Self::reader) before [`write`](Self::write) to keep read access.
/// Rust statement order has no effect on the clock edge. The simulator returns
/// zero for unwritten words. Generated Verilog leaves their contents unspecified.
///
/// ```
/// use koel::prelude::*;
/// Circuit::build("example", || {
///     let m = Mem::<8, 4>::new(input("clk"));
///     let rd = m.reader();
///     let a = m.read(input("addr_a"));
///     m.write(input("we"), input("addr_w"), input("data"));
///     output("a", a);
///     output("b", rd.read(input("addr_b")));
/// });
/// ```
#[derive(Debug)]
#[must_use = "a declared memory must be connected with .write(we, addr, data)"]
pub struct Mem<const W: usize, const A: usize, D = Sys>(MemReader<W, A, D>);

/// Copyable access to a memory. Each distinct read address can cost another port.
#[derive(Debug)]
pub struct MemReader<const W: usize, const A: usize, D = Sys>(Raw, PhantomData<fn() -> D>);

impl<const W: usize, const A: usize, D> Copy for MemReader<W, A, D> {}
impl<const W: usize, const A: usize, D> Clone for MemReader<W, A, D> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<const W: usize, const A: usize, D: Domain> Mem<W, A, D> {
    /// Create storage clocked on the rising edge of `clk`.
    pub fn new(clk: Clock<D>) -> Self {
        let raw = with_builder(|b| {
            let clock = b.own(clk.0);
            b.push(
                Op::Mem {
                    clock: Some(clock),
                    addr_bits: A,
                    init: None,
                },
                &[],
                W,
            )
        });
        Self(MemReader(raw, PhantomData))
    }

    /// Create a read-only memory with no clock and no write port, loaded from
    /// a `$readmemh` hex file.
    ///
    /// koel never reads the file. The generated Verilog loads it with
    /// `initial $readmemh(...)`, using the absolute path, so simulators and
    /// synthesis read it at their own start. Edit the file to change contents
    /// without re-elaborating. Words the file leaves out are unspecified.
    ///
    /// # Panics
    /// Panics if `path` does not exist.
    ///
    /// ```no_run
    /// use koel::prelude::*;
    /// Circuit::build("imem", || {
    ///     let rom = Mem::<32, 6>::rom("firmware.hex");
    ///     output("instr", rom.read(input("pc")));
    /// });
    /// ```
    #[must_use = "read the ROM through the returned MemReader"]
    pub fn rom(path: impl AsRef<Path>) -> MemReader<W, A, D> {
        let path = path.as_ref();
        let init = path
            .canonicalize()
            .unwrap_or_else(|e| panic!("koel: ROM file {}: {e}", path.display()));
        let raw = with_builder(|b| {
            b.push(
                Op::Mem {
                    clock: None,
                    addr_bits: A,
                    init: Some(init),
                },
                &[],
                W,
            )
        });
        MemReader(raw, PhantomData)
    }

    /// Obtain independent read access without allocating a port.
    pub fn reader(&self) -> MemReader<W, A, D> {
        self.0
    }

    /// Read combinationally.
    pub fn read(&self, addr: Signal<A, D>) -> Signal<W, D> {
        self.reader().read(addr)
    }

    /// Register the read result. A simultaneous write to the same address
    /// leaves the pre-write value in the output register.
    pub fn read_sync(&self, spec: &RegSpec<D>, addr: Signal<A, D>) -> Signal<W, D> {
        self.reader().read_sync(spec, addr)
    }

    /// Connect the only write port. Each rising edge with `we` high stores `data`.
    pub fn write(self, we: Signal<1, D>, addr: Signal<A, D>, data: Signal<W, D>) {
        with_builder(|b| {
            let inputs = [b.own(we.0), b.own(addr.0), b.own(data.0)];
            b.node_mut(self.reader().0).inputs.extend(inputs);
        });
    }
}

impl<const W: usize, const A: usize, D: Domain> MemReader<W, A, D> {
    /// Read combinationally.
    pub fn read(&self, addr: Signal<A, D>) -> Signal<W, D> {
        node(Op::MemRead, &[self.0, addr.0])
    }

    /// Register the read result, as in [`Mem::read_sync`].
    pub fn read_sync(&self, spec: &RegSpec<D>, addr: Signal<A, D>) -> Signal<W, D> {
        reg(spec, self.read(addr))
    }
}
