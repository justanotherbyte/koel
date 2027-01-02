//! `extern_module!`: typed Rust ports for a Verilog module, read with yosys at compile time.

use proc_macro2::{Span, TokenStream};
use quote::{format_ident, quote};
use std::path::PathBuf;
use std::process::Command;
use syn::parse::{Parse, ParseStream};
use syn::punctuated::Punctuated;
use syn::{Attribute, Error, Ident, LitStr, Token, Visibility, braced, bracketed};

pub struct ExternModule {
    attrs: Vec<Attribute>,
    vis: Visibility,
    name: Ident,
    files: Vec<LitStr>,
    module: LitStr,
    clocks: Vec<Ident>,
    defines: Vec<Ident>,
}

impl Parse for ExternModule {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let attrs = input.call(Attribute::parse_outer)?;
        let vis = input.parse()?;
        input.parse::<Token![mod]>()?;
        let name: Ident = input.parse()?;
        let body;
        braced!(body in input);
        let (mut files, mut module, mut clocks, mut defines) = (None, None, Vec::new(), Vec::new());
        while !body.is_empty() {
            let key: Ident = body.parse()?;
            body.parse::<Token![:]>()?;
            let list = |body: ParseStream| -> syn::Result<Punctuated<_, Token![,]>> {
                let items;
                bracketed!(items in body);
                Punctuated::parse_terminated(&items)
            };
            match key.to_string().as_str() {
                "files" => {
                    let items;
                    bracketed!(items in body);
                    let lits = Punctuated::<LitStr, Token![,]>::parse_terminated(&items)?;
                    files = Some(lits.into_iter().collect());
                }
                "module" => module = Some(body.parse()?),
                "clocks" => clocks = list(&body)?.into_iter().collect(),
                "defines" => defines = list(&body)?.into_iter().collect(),
                _ => {
                    return Err(Error::new_spanned(
                        key,
                        "koel: expected `files`, `module`, `clocks` or `defines`",
                    ));
                }
            }
            if !body.is_empty() {
                body.parse::<Token![,]>()?;
            }
        }
        let missing = |k| Error::new(name.span(), format!("koel: `extern_module!` needs `{k}`"));
        let files: Vec<LitStr> = files.ok_or_else(|| missing("files"))?;
        if files.is_empty() {
            return Err(missing("files"));
        }
        Ok(ExternModule {
            module: module.ok_or_else(|| missing("module"))?,
            attrs,
            vis,
            name,
            files,
            clocks,
            defines,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Direction {
    Input,
    Output,
    Inout,
}

struct PortInfo {
    direction: Direction,
    name: String,
    width: usize,
}

pub fn expand(m: ExternModule) -> syn::Result<TokenStream> {
    let root = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default());
    let files = m
        .files
        .iter()
        .map(|lit| {
            root.join(lit.value())
                .canonicalize()
                .map_err(|e| Error::new_spanned(lit, format!("koel: {}: {e}", lit.value())))
                .and_then(|p| {
                    p.to_str().map(str::to_owned).ok_or_else(|| {
                        Error::new_spanned(lit, "koel: the path must be valid UTF-8")
                    })
                })
        })
        .collect::<syn::Result<Vec<String>>>()?;
    let module = m.module.value();
    let defines: Vec<String> = m.defines.iter().map(Ident::to_string).collect();
    let ports =
        read_ports(&module, &files, &defines).map_err(|e| Error::new_spanned(&m.module, e))?;

    for c in &m.clocks {
        let ok = ports
            .iter()
            .any(|p| *c == p.name && p.direction != Direction::Inout && p.width == 1);
        if !ok {
            let msg = format!("koel: `{module}` has no 1-bit input or output `{c}`");
            return Err(Error::new_spanned(c, msg));
        }
    }
    let is_clock = |p: &PortInfo| m.clocks.iter().any(|c| *c == p.name);
    let ident = |p: &PortInfo| {
        syn::parse_str::<Ident>(&p.name)
            .or_else(|_| syn::parse_str::<Ident>(&format!("r#{}", p.name)))
            .map_err(|_| {
                let msg = format!("koel: port `{}` is not a Rust identifier", p.name);
                Error::new_spanned(&m.module, msg)
            })
    };

    let with_direction = |d| ports.iter().filter(move |p| p.direction == d);
    let data_in: Vec<&PortInfo> = with_direction(Direction::Input)
        .filter(|p| !is_clock(p))
        .collect();
    let outs: Vec<&PortInfo> = with_direction(Direction::Output).collect();
    let pads: Vec<&PortInfo> = with_direction(Direction::Inout).collect();
    let clock_ids: Vec<&Ident> = m
        .clocks
        .iter()
        .filter(|c| !outs.iter().any(|p| **c == p.name))
        .collect();
    let clock_names: Vec<String> = clock_ids.iter().map(|c| c.to_string()).collect();
    let in_ids = data_in
        .iter()
        .map(|p| ident(p))
        .collect::<syn::Result<Vec<_>>>()?;
    let in_names: Vec<&str> = data_in.iter().map(|p| p.name.as_str()).collect();
    let in_widths = data_in.iter().map(|p| p.width);
    let pad_ids = pads
        .iter()
        .map(|p| ident(p))
        .collect::<syn::Result<Vec<_>>>()?;
    let pad_names: Vec<&str> = pads.iter().map(|p| p.name.as_str()).collect();
    let pad_widths = pads.iter().map(|p| p.width);
    // Pins are often `Async`, so inouts get their own domain.
    let [pad_param, pad_bound, pad_arg] = if pads.is_empty() {
        [quote!(), quote!(), quote!()]
    } else {
        [quote!(, P = D), quote!(, P), quote!(, P)]
    };
    let out_ids = outs
        .iter()
        .map(|p| ident(p))
        .collect::<syn::Result<Vec<_>>>()?;
    let out_names: Vec<&str> = outs.iter().map(|p| p.name.as_str()).collect();
    let out_widths: Vec<usize> = outs.iter().map(|p| p.width).collect();
    let out_index = 0..outs.len();
    // A PLL's output is rarely in step with its input, so each output clock gets its own domain.
    let mut out_clocks = Vec::new();
    let out_types: Vec<TokenStream> = outs
        .iter()
        .map(|p| {
            if is_clock(p) {
                let domain = format_ident!("C{}", out_clocks.len());
                out_clocks.push(domain.clone());
                quote!(::koel::Clock<#domain>)
            } else {
                let width = p.width;
                quote!(::koel::Signal<#width, D>)
            }
        })
        .collect();
    let n_clocks = clock_ids.len();
    let inputs = format_ident!("inputs", span = Span::mixed_site());

    // `D` must appear in each struct, so a struct with no ports gets a marker field.
    let marker = |empty: bool| {
        empty.then(|| quote!(#[doc(hidden)] pub _domain: ::core::marker::PhantomData<fn() -> D>,))
    };
    let no_data_out = outs.iter().all(|p| is_clock(p));
    let marker_init = no_data_out.then(|| quote!(_domain: ::core::marker::PhantomData,));
    let (in_marker, out_marker) = (marker(data_in.is_empty()), marker(no_data_out));
    let ExternModule {
        attrs, vis, name, ..
    } = &m;
    let in_doc = format!("Inputs and inouts of `{module}`, except clocks.");
    let out_doc = format!("Outputs of `{module}`.");
    let fn_doc = format!(
        "Instantiate `{module}`. The generated Verilog holds a plain instance; \
         koel never defines the module, so synthesis must supply it."
    );
    Ok(quote! {
        #(#attrs)*
        #[allow(non_snake_case)]
        #vis mod #name {
            // Rebuild when the Verilog changes.
            #(const _: &[u8] = include_bytes!(#files);)*

            /// The Verilog module name.
            pub const MODULE: &str = #module;

            #[doc = #in_doc]
            pub struct Inputs<D = ::koel::Sys #pad_param> {
                #(pub #in_ids: ::koel::Signal<#in_widths, D>,)*
                #(pub #pad_ids: ::koel::Inout<#pad_widths, P>,)*
                #in_marker
            }

            #[doc = #out_doc]
            pub struct Outputs<D = ::koel::Sys #(, #out_clocks = D)*> {
                #(pub #out_ids: #out_types,)*
                #out_marker
            }

            #[doc = #fn_doc]
            pub fn instance<D: ::koel::Domain #pad_bound #(, #out_clocks: ::koel::Domain)*>(
                #(#clock_ids: ::koel::Clock<D>,)*
                #inputs: Inputs<D #pad_arg>,
            ) -> Outputs<D #(, #out_clocks)*> {
                let outs = ::koel::__private::instance(
                    MODULE,
                    &[#(#files),*],
                    &[#(#defines),*],
                    #n_clocks,
                    &[
                        #((#clock_names, ::koel::__private::raw(#clock_ids)),)*
                        #((#in_names, ::koel::__private::raw(#inputs.#in_ids)),)*
                        #((#pad_names, ::koel::__private::raw(#inputs.#pad_ids.q())),)*
                    ],
                    &[#((#out_names, #out_widths)),*],
                );
                Outputs {
                    #(#out_ids: ::koel::__private::signal(outs[#out_index]),)*
                    #marker_init
                }
            }
        }
    })
}

/// Ports after parameter defaults, from yosys `portlist`.
fn read_ports(module: &str, files: &[String], defines: &[String]) -> Result<Vec<PortInfo>, String> {
    // These strings go into a yosys script, so refuse anything that could end a command.
    let simple = |s: &str| {
        !s.is_empty()
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'$')
    };
    if !simple(module) || !defines.iter().all(|d| simple(d)) {
        return Err("koel: module and define names must be plain Verilog identifiers".into());
    }
    if let Some(f) = files.iter().find(|f| f.contains(['"', ';', '\n'])) {
        return Err(format!("koel: unsupported character in path {f}"));
    }
    let mut read = String::from("read_verilog -sv");
    for d in defines {
        read.push_str(&format!(" -D{d}"));
    }
    for f in files {
        read.push_str(&format!(" \"{f}\""));
    }
    let script = format!("{read}; tee -o /dev/stdout portlist {module}");
    let out = Command::new("yosys")
        .args(["-q", "-p", &script])
        .output()
        .map_err(|e| format!("koel: running yosys to read the ports: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "koel: yosys could not read `{module}`:\n{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    parse_portlist(module, &String::from_utf8_lossy(&out.stdout))
}

/// Lines like `module m`, then `input [7:0] data` for each port.
fn parse_portlist(module: &str, text: &str) -> Result<Vec<PortInfo>, String> {
    let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
    if lines.next() != Some(&format!("module {module}")) {
        return Err(format!("koel: no module `{module}` in the files"));
    }
    lines
        .map(|line| {
            let bad = || format!("koel: unexpected yosys output `{line}`");
            let mut words = line.split_whitespace();
            let (Some(dir), Some(range), Some(name), None) =
                (words.next(), words.next(), words.next(), words.next())
            else {
                return Err(bad());
            };
            let direction = match dir {
                "input" => Direction::Input,
                "output" => Direction::Output,
                "inout" => Direction::Inout,
                _ => return Err(bad()),
            };
            let (hi, lo) = range
                .strip_prefix('[')
                .and_then(|r| r.strip_suffix(']'))
                .and_then(|r| r.split_once(':'))
                .ok_or_else(bad)?;
            let [hi, lo] = [hi, lo].map(|n| n.parse::<usize>().map_err(|_| bad()));
            Ok(PortInfo {
                direction,
                name: name.to_string(),
                width: hi?.abs_diff(lo?) + 1,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portlist_widths_and_directions() {
        let text = "module m\ninput [0:0] clk\ninput [9:2] a\noutput [0:3] q\ninout [0:0] x\n";
        let p = parse_portlist("m", text).unwrap();
        let got: Vec<_> = p
            .iter()
            .map(|p| (p.direction, p.name.as_str(), p.width))
            .collect();
        use Direction::*;
        assert_eq!(
            got,
            [
                (Input, "clk", 1),
                (Input, "a", 8),
                (Output, "q", 4),
                (Inout, "x", 1)
            ]
        );
        assert!(parse_portlist("m", "module other\n").map(|_| ()).is_err());
    }

    #[test]
    fn clocks_must_be_one_bit_inputs_or_outputs() {
        let expand_with = |module: &str, clock: &str| {
            let (file, clock) = (
                format!("../koel/tests/{module}.v"),
                format_ident!("{clock}"),
            );
            let m = quote!(mod m { files: [#file], module: #module, clocks: [#clock] });
            expand(syn::parse2(m).unwrap()).map(|_| ())
        };
        assert!(expand_with("pll", "clk_in").is_ok());
        assert!(expand_with("pll", "clk_half").is_ok());
        for (module, bad) in [("pll", "count"), ("pll", "missing"), ("iobuf", "IO")] {
            assert_eq!(
                expand_with(module, bad).unwrap_err().to_string(),
                format!("koel: `{module}` has no 1-bit input or output `{bad}`")
            );
        }
    }
}
