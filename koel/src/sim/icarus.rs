//! Icarus Verilog backend: a generated testbench reads commands from stdin.
//!
//! Each line is `<cmd> <id> <hex value>`: `set` drives port `id`, `release`
//! stops driving inout `id`, `eval`
//! advances time by 1 so continuous assigns settle, and `get` prints signal
//! `id` with `%h`. Only `get` waits for a reply.

use super::{
    Error, Index, Logic, Simulator, build_once, cache_dir, extern_sources, run, tool_error,
};
use crate::hdl::{HDLTransformer, Output, Verilog};
use crate::{Bits, Circuit};
use std::fmt::Write as _;
use std::io::{BufRead, BufReader, BufWriter, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::OnceLock;

/// A circuit compiled with `iverilog` and running in its own `vvp` process.
pub struct Icarus {
    child: Child,
    // `None` once dropped, so `vvp` reads EOF and exits.
    tx: Option<BufWriter<ChildStdin>>,
    rx: BufReader<ChildStdout>,
}

impl Simulator for Icarus {
    fn open(circuit: &Circuit, index: &Index, vcd: Option<&Path>) -> Result<Self, Error> {
        let rtl = Verilog.transform(circuit);
        let tb = testbench(index);
        let (externs, key) = extern_sources(circuit)?;
        let dir = cache_dir(
            "icarus",
            &[version()?.as_bytes(), rtl.as_bytes(), tb.as_bytes(), &key],
        );
        build_once(&dir, |tmp| {
            Verilog.write(std::slice::from_ref(circuit), Output::Directory(tmp))?;
            std::fs::write(tmp.join("koel_tb.v"), &tb)?;
            run(Command::new("iverilog")
                .current_dir(tmp)
                // `-s`: extern files may hold modules nothing instantiates, which would be roots too.
                .args([
                    "-g2005",
                    "-s",
                    "koel_tb",
                    "-o",
                    "sim.vvp",
                    "-c",
                    "filelist.f",
                    "koel_tb.v",
                ])
                .args(&externs))?;
            Ok(())
        })?;
        let mut vvp = Command::new("vvp");
        vvp.current_dir(&dir).args(["-n", "sim.vvp"]);
        if let Some(path) = vcd {
            vvp.arg(format!("+vcd={}", path.display()));
        }
        let mut child = vvp
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|e| tool_error("vvp", e))?;
        Ok(Icarus {
            tx: child.stdin.take().map(BufWriter::new),
            rx: BufReader::new(child.stdout.take().expect("stdout is piped")),
            child,
        })
    }

    fn set(&mut self, id: u32, value: &Bits) {
        self.send("set", id, value);
    }

    fn release(&mut self, id: u32) {
        self.send("release", id, 0);
    }

    fn get(&mut self, id: u32) -> Logic {
        self.send("get", id, 0);
        let tx = self.tx.as_mut().expect("open until drop");
        tx.flush().expect("koel: vvp exited");
        // vvp also prints its own warnings (e.g. a short $readmemh file) to stdout.
        let mut line = String::new();
        loop {
            line.clear();
            let n = self.rx.read_line(&mut line).expect("koel: vvp exited");
            assert!(n > 0, "koel: vvp exited");
            match line.trim().strip_prefix("koel ") {
                Some(value) => return parse_hex(value),
                None => eprint!("{line}"),
            }
        }
    }

    fn eval(&mut self) {
        self.send("eval", 0, 0);
    }
}

impl Icarus {
    fn send(&mut self, cmd: &str, id: u32, value: impl std::fmt::LowerHex) {
        let tx = self.tx.as_mut().expect("open until drop");
        writeln!(tx, "{cmd} {id} {value:x}").expect("koel: vvp exited");
    }
}

impl Drop for Icarus {
    fn drop(&mut self) {
        drop(self.tx.take());
        let _ = self.child.wait();
    }
}

/// `iverilog -V`, once per process. Part of the cache key.
fn version() -> Result<&'static str, Error> {
    static VERSION: OnceLock<String> = OnceLock::new();
    if let Some(v) = VERSION.get() {
        return Ok(v);
    }
    let out = run(Command::new("iverilog").arg("-V"))?;
    let first = out.lines().next().unwrap_or_default().to_string();
    Ok(VERSION.get_or_init(|| first))
}

/// `%h` text to a value. Any `x`, `z`, `X` or `Z` digit makes it unknown.
fn parse_hex(text: &str) -> Logic {
    let known = !text.is_empty() && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    if known {
        Logic::Known(Bits::from_hex(text))
    } else {
        Logic::Unknown(text.to_string())
    }
}

fn testbench(index: &Index) -> String {
    let mut regs = String::new();
    let mut ports = Vec::new();
    let mut sets = String::new();
    let mut releases = String::new();
    let mut gets = String::new();
    let mut val_width = 64;
    for (id, s) in index.signals.iter().enumerate() {
        if s.input {
            val_width = val_width.max(s.width);
            let reg = format!("koel_in_{id}");
            let _ = writeln!(regs, "  reg [{}:0] {reg} = 0;", s.width - 1);
            ports.push(format!(".{}({reg})", s.hdl));
            let _ = writeln!(sets, "          {id}: {reg} = val;");
        }
        if s.inout {
            val_width = val_width.max(s.width);
            let (reg, net, w) = (format!("koel_in_{id}"), format!("koel_io_{id}"), s.width);
            let _ = writeln!(regs, "  reg [{}:0] {reg} = {w}'bz;", w - 1);
            let _ = writeln!(regs, "  wire [{}:0] {net} = {reg};", w - 1);
            ports.push(format!(".{}({net})", s.hdl));
            let _ = writeln!(sets, "          {id}: {reg} = val;");
            let _ = writeln!(releases, "          {id}: {reg} = {w}'bz;");
        }
        let _ = writeln!(
            gets,
            "          {id}: $display(\"koel %h\", dut.{});",
            s.hdl
        );
    }
    let module = &index.module;
    let ports = ports.join(", ");
    let val_msb = val_width - 1;
    // The $fscanf format has no trailing "\n": trailing whitespace in a scanf
    // format keeps reading until the next command arrives, so a `get` would hang.
    format!(
        r#"`timescale 1ns/1ns
module koel_tb;
{regs}
  {module} dut ({ports});

  // A plusarg, not part of the testbench text, so one build serves both.
  reg [8*4096-1:0] vcd;
  initial if ($value$plusargs("vcd=%s", vcd)) begin
    $dumpfile(vcd);
    $dumpvars(0, dut);
  end

  integer stdin = 32'h8000_0000;
  integer r, id;
  reg [63:0] cmd;
  reg [{val_msb}:0] val;

  initial begin
    forever begin
      r = $fscanf(stdin, "%s %d %h", cmd, id, val);
      if (r != 3) $finish;
      case (cmd)
        "set": case (id)
{sets}          default: ;
        endcase
        "release": case (id)
{releases}          default: ;
        endcase
        "eval": #1;
        "get": begin
          case (id)
{gets}          default: ;
          endcase
          $fflush;
        end
      endcase
    end
  end
endmodule
"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_with_x_or_z_is_unknown() {
        assert_eq!(parse_hex("2a"), 42);
        assert_eq!(parse_hex("ffffffffffffffff"), u64::MAX);
        let wide = "1".to_string() + &"0".repeat(128);
        assert_eq!(parse_hex(&wide), Bits::from_hex(&wide));
        for text in ["xx", "z1", "X1", "Z1", "", "0000x"] {
            assert_eq!(parse_hex(text), Logic::Unknown(text.into()));
        }
    }
}
