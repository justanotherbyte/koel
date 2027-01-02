//! Proc macros for koel. Use them through the `koel` crate.

mod cat;
mod comparisons;
mod extern_module;
mod pins;
mod select;

use proc_macro::TokenStream;
use proc_macro2::TokenStream as TokenStream2;
use quote::{format_ident, quote};
use syn::ext::IdentExt;
use syn::punctuated::Punctuated;
use syn::visit_mut::{self, VisitMut};
use syn::{
    Error, Expr, FnArg, Ident, ItemFn, Local, Pat, ReturnType, Stmt, Token, Type, parse_quote,
};

/// Turn a function on `Signal`s into a hardware module.
///
/// Generates a braced `struct <fn_name> {}` (type namespace only, so it
/// coexists with the fn) whose `circuit()` returns a `koel::Circuit`.
/// Parameters become input ports. A `#[derive(Interface)]` parameter `bus`
/// gives one input port per field, named `bus_field`. An `Inout` parameter becomes
/// an `inout` port. A module with one may return nothing.
/// A single `Signal` return becomes port `out`.
/// A `#[derive(Interface)]` struct return gives one port per field, named after
/// the field (nested structs give `outer_inner`).
/// A tuple return takes port names from a tail like `(sum, carry)` of plain
/// names (every `return` must agree); anything else is a compile error unless
/// `#[koel::module(outputs(a, b))]` names the ports. Generic parameters move
/// to `circuit`: `fn add<const N: usize>` gives `add::circuit::<4>()`.
/// `modules()` returns one circuit per module instead of inlining module calls.
/// Every `let x = ...;` holding a `Signal` names that node `x`.
/// Comparisons involving signals produce a one-bit signal. For example,
/// `(x >= 3) & (x < 8)` builds a range check. Use explicit methods such
/// as `x.lt(8)` inside other macro invocations and ordinary helper functions.
/// A slice with literal bounds has a known width, so `x.bits(7, 0)` is a `Signal<8>`.
#[proc_macro_attribute]
pub fn module(attr: TokenStream, item: TokenStream) -> TokenStream {
    let mut f = syn::parse_macro_input!(item as ItemFn);
    // On error, keep the fn so its body still type-checks and the only error is ours.
    expand(attr.into(), &mut f)
        .unwrap_or_else(|e| {
            let err = e.into_compile_error();
            quote!(#f #err)
        })
        .into()
}

fn expand(attr: TokenStream2, f: &mut ItemFn) -> syn::Result<TokenStream2> {
    let mut explicit: Option<Vec<String>> = None;
    let parser = syn::meta::parser(|meta| {
        if meta.path.is_ident("outputs") {
            let content;
            syn::parenthesized!(content in meta.input);
            let names = Punctuated::<Ident, Token![,]>::parse_terminated(&content)?;
            explicit = Some(names.iter().map(|i| i.unraw().to_string()).collect());
            Ok(())
        } else {
            Err(meta.error("koel: unknown module option, expected `outputs(...)`"))
        }
    });
    syn::parse::Parser::parse2(parser, attr)?;

    if let Some(l) = f.sig.generics.lifetimes().next() {
        return Err(Error::new_spanned(
            l,
            "koel: modules cannot have lifetime parameters",
        ));
    }

    let (params, patterns): (Vec<Ident>, Vec<Pat>) = f
        .sig
        .inputs
        .iter()
        .map(|arg| match arg {
            FnArg::Typed(pt) => match &*pt.pat {
                Pat::Ident(pi) => Ok((pi.ident.clone(), (*pt.pat).clone())),
                p => Err(Error::new_spanned(
                    p,
                    "koel: module parameters must be plain identifiers",
                )),
            },
            FnArg::Receiver(r) => Err(Error::new_spanned(r, "koel: modules cannot take `self`")),
        })
        .collect::<syn::Result<Vec<_>>>()?
        .into_iter()
        .unzip();

    let mut port_tys: Vec<&Type> = Vec::new();
    for arg in &f.sig.inputs {
        if let FnArg::Typed(pt) = arg {
            port_tys.push(&pt.ty);
        }
    }

    let input_tys = port_tys.clone();

    // None = single return value, Some(n) = n-tuple.
    let tuple_len = match &f.sig.output {
        ReturnType::Default => Some(0),
        ReturnType::Type(_, ty) => match &**ty {
            Type::Tuple(t) => {
                port_tys.extend(&t.elems);
                Some(t.elems.len())
            }
            ty => {
                port_tys.push(ty);
                None
            }
        },
    };
    let n_out = tuple_len.unwrap_or(1);
    let port_shapes: Vec<_> = port_tys
        .iter()
        .map(|ty| quote!(<#ty as ::koel::__private::Shaped>::SHAPE))
        .collect();
    let n_ports = port_shapes.len();
    let check_ports = (n_out == 0).then(|| {
        quote! {
            const {
                ::core::assert!(
                    false #(|| <#input_tys as ::koel::__private::Shaped>::HAS_INOUT)*,
                    "koel: a module must return at least one signal or take an `Inout`"
                )
            };
        }
    });

    let names: Vec<String> = match explicit {
        Some(names) if names.len() != n_out => {
            return Err(Error::new_spanned(
                &f.sig.output,
                format!(
                    "koel: `outputs(...)` lists {} names but the module returns {n_out} values",
                    names.len()
                ),
            ));
        }
        Some(names) => names,
        // A bare return has no name: a signal is `out`, a struct's fields get no prefix.
        None if tuple_len.is_none() => vec![String::new()],
        None if n_out == 0 => Vec::new(),
        None => tail_names(f, n_out)?,
    };
    let param_names: Vec<String> = params.iter().map(|p| p.unraw().to_string()).collect();
    let port_names = param_names.iter().chain(&names);

    comparisons::Comparisons.visit_block_mut(&mut f.block);
    NameLets.visit_block_mut(&mut f.block);

    let fname = f.sig.ident.clone();
    let fname_str = fname.unraw().to_string();
    let (_, ty_g, _) = f.sig.generics.split_for_impl();
    let turbofish = ty_g.as_turbofish();
    let instance_outs = quote! {
        #(::koel::Interface::from_leaves(#names, &mut |port, w| __koel_instance.output(port, w))),*
    };
    let instance_outs = match n_out {
        // A one-element tuple needs its comma.
        1 if tuple_len.is_some() => quote!((#instance_outs,)),
        _ => quote!((#instance_outs)),
    };
    let mut prologue: Vec<Stmt> = vec![parse_quote! {
        if ::koel::__private::Submodule::is_split() {
            let mut __koel_inputs = ::std::vec::Vec::new();
            #(::koel::Port::connect(&#params, #param_names, &mut __koel_inputs);)*
            let __koel_instance = ::koel::__private::Submodule::new(
                &#fname::__koel_name #turbofish (),
                __koel_inputs,
                #fname::__koel_elaborate #turbofish,
            );
            let __koel_outputs = #instance_outs;
            __koel_instance.forward_outputs();
            return __koel_outputs;
        }
    }];
    // The code above reads every parameter. Bind each again so rustc still warns
    // about one the body never uses.
    for (arg, (p, pattern)) in f.sig.inputs.iter_mut().zip(params.iter().zip(&patterns)) {
        prologue.push(parse_quote!(let #pattern = #p;));
        if let FnArg::Typed(pt) = arg {
            *pt.pat = parse_quote!(#p);
        }
    }
    prologue.push(parse_quote!(let __koel_scope = ::koel::__private::ModuleScope::enter();));
    f.block.stmts.splice(0..0, prologue);

    let vis = &f.vis;
    let outs: Vec<Ident> = (0..n_out)
        .map(|i| format_ident!("__koel_out_{i}"))
        .collect();
    let (impl_g, ty_g, where_g) = f.sig.generics.split_for_impl();
    let turbofish = ty_g.as_turbofish();
    let consts = f.sig.generics.const_params().map(|p| &p.ident);
    let bind = match tuple_len {
        None => quote!(let #(#outs)* = #fname #turbofish (#(#params),*);),
        Some(_) => quote!(let (#(#outs,)*) = #fname #turbofish (#(#params),*);),
    };
    let doc = format!("Elaborate `{fname_str}` into one flat `koel::Circuit`.");
    let modules_doc = format!(
        "Elaborate `{fname_str}` into one `koel::Circuit` per module, children first.\n\n\
         A module's const arguments are part of its name, such as `fifo_8` for `fifo::<8>`. \
         Use [`circuit`](Self::circuit) for simulation and formal checks."
    );

    Ok(quote! {
        #f

        #[doc = concat!("Generated by `#[koel::module]` for `", #fname_str, "`.")]
        #[allow(non_camel_case_types)]
        #vis struct #fname {}

        impl #fname {
            #[doc(hidden)]
            pub const fn __koel_ports #impl_g ()
                -> [(&'static str, ::koel::pins::Shape); #n_ports] #where_g
            {
                [#((#port_names, #port_shapes)),*]
            }

            #[doc = #doc]
            pub fn circuit #impl_g () -> ::koel::Circuit #where_g {
                ::koel::Circuit::build(#fname_str, #fname::__koel_elaborate #turbofish)
            }

            #[doc = #modules_doc]
            #[allow(dead_code)]
            pub fn modules #impl_g () -> ::std::vec::Vec<::koel::Circuit> #where_g {
                ::koel::__private::build_modules(
                    &#fname::circuit #turbofish (),
                    &#fname::__koel_name #turbofish (),
                    #fname::__koel_elaborate #turbofish,
                )
            }

            #[doc(hidden)]
            pub fn __koel_name #impl_g () -> ::std::string::String #where_g {
                [
                    ::std::string::ToString::to_string(#fname_str),
                    #(::std::string::ToString::to_string(&#consts),)*
                ]
                .join("_")
            }

            #[doc(hidden)]
            pub fn __koel_elaborate #impl_g () #where_g {
                #check_ports
                ::koel::__private::enter_top();
                #(let #params = ::koel::Port::input(#param_names);)*
                #bind
                #(::koel::Interface::output_ports(#outs, #names);)*
            }
        }
    })
}

/// Map a module's ports to package pins, checked while the crate compiles.
///
/// ```ignore
/// use koel_vivado::{Lvcmos33, Pin};
///
/// #[koel::pins(blink::<2>)]
/// struct Board {
///     clk: Pin<"E3", Lvcmos33>,
///     led: (Pin<"H5", Lvcmos33>, Pin<"J5", Lvcmos33>), // bit 0 first
/// }
/// ```
///
/// Each field names a port. A nested `#[koel::pins]` struct `uart` holds the ports
/// `uart_field`. The build fails if a port has no pin or the wrong number of pins, if a
/// field isn't a port, or if a pin is used twice. `Board::circuit()` elaborates the module
/// with the same generics. Without a module, the struct is only for nesting.
#[proc_macro_attribute]
pub fn pins(attr: TokenStream, item: TokenStream) -> TokenStream {
    let module = if attr.is_empty() {
        None
    } else {
        Some(syn::parse_macro_input!(attr as syn::Path))
    };
    pins::expand(module, syn::parse_macro_input!(item as syn::ItemStruct))
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

/// A `#[test]` that runs on a fresh simulation of a `#[koel::module]`.
///
/// `#[koel::test(counter)] fn counts(dut: &mut Dut<Icarus>) { .. }` elaborates
/// `counter::circuit()`, opens it with the backend named by the parameter type,
/// and calls the body. Generic modules take their arguments as in a path:
/// `#[koel::test(adder::<4>)]`. Other attributes, such as `#[should_panic]`, stay
/// on the generated test.
#[proc_macro_attribute]
pub fn test(attr: TokenStream, item: TokenStream) -> TokenStream {
    let module = syn::parse_macro_input!(attr as syn::Path);
    let f = syn::parse_macro_input!(item as ItemFn);
    expand_test(module, f)
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

fn expand_test(mut module: syn::Path, f: ItemFn) -> syn::Result<TokenStream2> {
    let Some(last) = module.segments.last_mut() else {
        return Err(Error::new_spanned(&module, "expected a module path"));
    };
    let generics = match std::mem::replace(&mut last.arguments, syn::PathArguments::None) {
        syn::PathArguments::None => quote!(),
        syn::PathArguments::AngleBracketed(a) => {
            let args = a.args;
            quote!(::<#args>)
        }
        syn::PathArguments::Parenthesized(p) => {
            return Err(Error::new_spanned(p, "expected a module path"));
        }
    };
    if f.sig.inputs.len() != 1 {
        return Err(Error::new_spanned(
            &f.sig,
            "a koel test takes one parameter, such as `dut: &mut Dut<Icarus>`",
        ));
    }
    let ItemFn {
        attrs, vis, sig, ..
    } = &f;
    let name = &sig.ident;
    let mut body = f.clone();
    body.attrs.clear();
    body.vis = syn::Visibility::Inherited;
    body.sig.ident = format_ident!("__koel_body");
    Ok(quote! {
        #[::core::prelude::v1::test]
        #(#attrs)*
        #vis fn #name() {
            #body
            let __koel_circuit = #module::circuit #generics ();
            let mut __koel_dut = ::koel::sim::Dut::open_test(
                &__koel_circuit,
                ::core::concat!(::core::module_path!(), "::", ::core::stringify!(#name)),
            )
                .unwrap_or_else(|e| panic!("{e}"));
            __koel_body(&mut __koel_dut)
        }
    })
}

/// A `#[test]` that checks properties with a model checker.
///
/// `#[koel::formal(fifo::<8>, prove)] fn fifo_ok() {}` checks the properties of
/// `fifo::<8>::circuit()` with every input free. A harness takes a parameter
/// instead: `#[koel::formal(prove)] fn env(f: &mut Formal<Ric3>) { .. }` runs the
/// body in a fresh circuit and checks its properties with the checker in the type.
/// Comparisons in the body build hardware, as in [`macro@module`].
/// The mode is `bmc = N` (the default, with N = 20), `prove` or `cover = N`.
/// With a module, `checker = C` picks the checker (default `Ric3`).
#[proc_macro_attribute]
pub fn formal(attr: TokenStream, item: TokenStream) -> TokenStream {
    let f = syn::parse_macro_input!(item as ItemFn);
    expand_formal(attr.into(), f)
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

fn expand_formal(attr: TokenStream2, f: ItemFn) -> syn::Result<TokenStream2> {
    let mut module: Option<syn::Path> = None;
    let mut mode: Option<TokenStream2> = None;
    let mut checker: Option<syn::Path> = None;
    let parser = |input: syn::parse::ParseStream| {
        while !input.is_empty() {
            let fork = input.fork();
            let key = fork.parse::<Ident>().ok().map(|i| i.to_string());
            let is_key = fork.peek(Token![=]) || fork.peek(Token![,]) || fork.is_empty();
            match key.as_deref() {
                Some("prove" | "bmc" | "cover") if is_key && mode.is_some() => {
                    return Err(
                        input.error("koel: give one mode: `bmc = N`, `prove` or `cover = N`")
                    );
                }
                Some("prove") if is_key => {
                    input.parse::<Ident>()?;
                    mode = Some(quote!(::koel::formal::Mode::Prove));
                }
                Some(k @ ("bmc" | "cover")) if is_key => {
                    input.parse::<Ident>()?;
                    input.parse::<Token![=]>()?;
                    let depth: syn::LitInt = input.parse()?;
                    mode = Some(if k == "bmc" {
                        quote!(::koel::formal::Mode::Bmc { depth: #depth })
                    } else {
                        quote!(::koel::formal::Mode::Cover { depth: #depth })
                    });
                }
                Some("checker") if is_key => {
                    input.parse::<Ident>()?;
                    input.parse::<Token![=]>()?;
                    checker = Some(input.parse()?);
                }
                _ if module.is_none() => module = Some(input.parse()?),
                _ => {
                    return Err(input.error(
                        "koel: expected `bmc = N`, `prove`, `cover = N` or `checker = ..`",
                    ));
                }
            }
            if !input.is_empty() {
                input.parse::<Token![,]>()?;
            }
        }
        Ok(())
    };
    syn::parse::Parser::parse2(parser, attr)?;
    let mode = mode.unwrap_or_else(|| quote!(::koel::formal::Mode::Bmc { depth: 20 }));

    let ItemFn {
        attrs,
        vis,
        sig,
        block,
    } = &f;
    let name = &sig.ident;
    let test = quote!(::core::concat!(
        ::core::module_path!(),
        "::",
        ::core::stringify!(#name)
    ));
    let call = match (module, sig.inputs.len()) {
        (Some(mut module), 0) => {
            if !block.stmts.is_empty() {
                return Err(Error::new_spanned(
                    block,
                    "koel: a formal check of a module has an empty body",
                ));
            }
            let last = module.segments.last_mut().unwrap();
            let generics = match std::mem::replace(&mut last.arguments, syn::PathArguments::None) {
                syn::PathArguments::AngleBracketed(a) => {
                    let args = a.args;
                    quote!(::<#args>)
                }
                _ => quote!(),
            };
            let checker = checker.map_or(quote!(::koel::formal::Ric3), |c| quote!(#c));
            quote!(::koel::formal::run::<#checker>(&#module::circuit #generics (), #mode, #test);)
        }
        (None, 1) => {
            if let Some(c) = checker {
                return Err(Error::new_spanned(
                    c,
                    "koel: a harness takes its checker from its parameter type, `Formal<C>`",
                ));
            }
            let mut body = f.clone();
            body.attrs.clear();
            body.vis = syn::Visibility::Inherited;
            body.sig.ident = format_ident!("__koel_body");
            comparisons::Comparisons.visit_block_mut(&mut body.block);
            quote! {
                #body
                ::koel::formal::run_harness(::core::stringify!(#name), #mode, #test, __koel_body);
            }
        }
        _ => {
            return Err(Error::new_spanned(
                sig,
                "koel: a formal test names a module and takes no parameter, or is a harness with one parameter `f: &mut Formal<Ric3>`",
            ));
        }
    };
    Ok(quote! {
        #[::core::prelude::v1::test]
        #(#attrs)*
        #vis fn #name() {
            #call
        }
    })
}

const NAME_HINT: &str =
    "bind it with `let` first, or name the outputs with `#[koel::module(outputs(..))]`";

/// Port names from the tail `(a, b, ...)`. Every `return (..)` must use the same names.
fn tail_names(f: &ItemFn, n: usize) -> syn::Result<Vec<String>> {
    let tail = match f.block.stmts.last() {
        Some(Stmt::Expr(Expr::Return(r), _)) => r.expr.as_deref(),
        Some(Stmt::Expr(e, None)) => Some(e),
        _ => None,
    };
    let Some(tail) = tail else {
        let msg = "koel: end the module with a tuple of names like `(sum, cout)`, or name the outputs with `#[koel::module(outputs(..))]`";
        return Err(Error::new_spanned(&f.block, msg));
    };
    let names = tuple_names(tail, n)?;
    let mut returns = Returns(Vec::new());
    syn::visit::visit_block(&mut returns, &f.block);
    for r in returns.0 {
        let got = match r.expr.as_deref() {
            Some(e) => tuple_names(e, n)?,
            None => Vec::new(),
        };
        if got != names {
            let msg = format!(
                "koel: this `return` names outputs ({}) but the module's tail names ({})",
                got.join(", "),
                names.join(", ")
            );
            return Err(Error::new_spanned(r, msg));
        }
    }
    Ok(names)
}

/// Names from `(a, b, ...)` of plain identifiers.
fn tuple_names(e: &Expr, n: usize) -> syn::Result<Vec<String>> {
    let Expr::Tuple(t) = e else {
        return Err(Error::new_spanned(
            e,
            "koel: can't read output names from this expression; return a tuple of names like `(sum, cout)`, or name the outputs with `#[koel::module(outputs(..))]`",
        ));
    };
    if t.elems.len() != n {
        return Err(Error::new_spanned(
            t,
            format!("koel: expected {n} outputs, found {}", t.elems.len()),
        ));
    }
    t.elems
        .iter()
        .enumerate()
        .map(|(i, e)| {
            match e {
                Expr::Path(p) if p.qself.is_none() => {
                    p.path.get_ident().map(|i| i.unraw().to_string())
                }
                _ => None,
            }
            .ok_or_else(|| {
                Error::new_spanned(
                    e,
                    format!("koel: output {i} is an expression, not a name; {NAME_HINT}"),
                )
            })
        })
        .collect()
}

/// `return` expressions of the module body, skipping closures and nested items.
struct Returns(Vec<syn::ExprReturn>);

impl<'a> syn::visit::Visit<'a> for Returns {
    fn visit_expr_return(&mut self, r: &'a syn::ExprReturn) {
        self.0.push(r.clone());
        syn::visit::visit_expr_return(self, r);
    }
    fn visit_expr_closure(&mut self, _: &'a syn::ExprClosure) {}
    fn visit_item(&mut self, _: &'a syn::Item) {}
}

/// Rewrites `let x = e;` to name `e`'s node `x` when `e` is a `Signal`.
struct NameLets;

impl VisitMut for NameLets {
    fn visit_local_mut(&mut self, l: &mut Local) {
        visit_mut::visit_local_mut(self, l);
        let (ident, ty) = match &l.pat {
            Pat::Ident(pi) => (&pi.ident, None),
            Pat::Type(pt) => match &*pt.pat {
                Pat::Ident(pi) => (&pi.ident, Some((*pt.ty).clone())),
                _ => return,
            },
            _ => return,
        };
        let name = ident.unraw().to_string();
        let Some(init) = &mut l.init else { return };
        if init.diverge.is_some() {
            return;
        }
        let e = &init.expr;
        let wrap = match ty {
            Some(t) => quote!(::koel::__private::Named::<#t>),
            None => quote!(::koel::__private::Named),
        };
        init.expr = parse_quote!({
            #[allow(unused_imports)]
            use ::koel::__private::NameAny as _;
            #wrap(#e).__koel_name(#name)
        });
    }

    // Leave nested items (fns, impls) alone.
    fn visit_item_mut(&mut self, _: &mut syn::Item) {}
}

/// `#[derive(Bundle)]` on a struct of signals (or nested bundles) in one domain.
///
/// Generates `impl<__KoelD> Bundle<__KoelD> for S where Field: Bundle<__KoelD>, ...`,
/// so `reg`, `reg_fb` and `mux` work on the whole struct and reject a struct
/// whose fields sit in a different domain than the clock or select. Also generates
/// `Operand<S> for S`, so the struct can be a `mux` branch or a `select!` value.
#[proc_macro_derive(Bundle)]
pub fn derive_bundle(item: TokenStream) -> TokenStream {
    let input = syn::parse_macro_input!(item as syn::DeriveInput);
    derive_bundle_impl(&input)
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

fn derive_bundle_impl(input: &syn::DeriveInput) -> syn::Result<TokenStream2> {
    let syn::Data::Struct(data) = &input.data else {
        return Err(Error::new_spanned(
            input,
            "koel: `Bundle` can only be derived for structs",
        ));
    };
    let name = &input.ident;
    let mut generics = input.generics.clone();
    generics.params.push(parse_quote!(__KoelD));
    let (impl_g, _, _) = generics.split_for_impl();
    let (self_impl_g, ty_g, self_where) = input.generics.split_for_impl();
    let mut where_clause = input
        .generics
        .where_clause
        .clone()
        .unwrap_or_else(|| parse_quote!(where));
    for f in &data.fields {
        let ty = &f.ty;
        where_clause
            .predicates
            .push(parse_quote!(#ty: ::koel::Bundle<__KoelD>));
    }
    let members: Vec<syn::Member> = data.fields.members().collect();
    let tys = data.fields.iter().map(|f| &f.ty);
    Ok(quote! {
        impl #self_impl_g ::koel::Operand<#name #ty_g> for #name #ty_g #self_where {
            fn into_operand(self) -> Self {
                self
            }
        }

        impl #impl_g ::koel::Bundle<__KoelD> for #name #ty_g #where_clause {
            fn from_leaves(leaf: &mut dyn FnMut(usize) -> ::koel::ir::Raw) -> Self {
                Self { #(#members: <#tys as ::koel::Bundle<__KoelD>>::from_leaves(leaf),)* }
            }
            fn leaves(&self, out: &mut Vec<::koel::ir::Raw>) {
                #(::koel::Bundle::<__KoelD>::leaves(&self.#members, out);)*
            }
        }
    })
}

/// `#[derive(Interface)]` on a struct of signals (or nested interfaces).
///
/// A module returning it gets one output port per field, named `prefix_field`.
/// A module parameter `bus` of this type gets one input port per field, `bus_field`.
/// No domain bound, so the fields may sit in different domains.
#[proc_macro_derive(Interface)]
pub fn derive_interface(item: TokenStream) -> TokenStream {
    let input = syn::parse_macro_input!(item as syn::DeriveInput);
    derive_interface_impl(&input)
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

fn derive_interface_impl(input: &syn::DeriveInput) -> syn::Result<TokenStream2> {
    let syn::Data::Struct(data) = &input.data else {
        return Err(Error::new_spanned(
            input,
            "koel: `Interface` can only be derived for structs",
        ));
    };
    let name = &input.ident;
    let (impl_g, ty_g, _) = input.generics.split_for_impl();
    // `for<'a>` keeps a bound on a concrete field type from being a hard error here.
    let bounds = |tr: TokenStream2| {
        let mut w = input
            .generics
            .where_clause
            .clone()
            .unwrap_or_else(|| parse_quote!(where));
        for f in &data.fields {
            let ty = &f.ty;
            w.predicates.push(parse_quote!(for<'__koel> #ty: #tr));
        }
        w
    };
    let out_where = bounds(quote!(::koel::Interface));
    let in_where = bounds(quote!(::koel::Port));
    let shape_where = bounds(quote!(::koel::__private::Shaped));
    let members: Vec<syn::Member> = data.fields.members().collect();
    let fields: Vec<String> = members
        .iter()
        .map(|m| match m {
            syn::Member::Named(i) => i.unraw().to_string(),
            syn::Member::Unnamed(i) => i.index.to_string(),
        })
        .collect();
    let tys: Vec<_> = data.fields.iter().map(|f| &f.ty).collect();
    Ok(quote! {
        impl #impl_g ::koel::__private::Shaped for #name #ty_g #shape_where {
            const SHAPE: ::koel::pins::Shape = ::koel::pins::Shape::Group(
                &[#((#fields, <#tys as ::koel::__private::Shaped>::SHAPE)),*],
            );
            const HAS_INOUT: bool =
                false #(|| <#tys as ::koel::__private::Shaped>::HAS_INOUT)*;
        }

        impl #impl_g ::koel::Interface for #name #ty_g #out_where {
            fn output_ports(self, prefix: &str) {
                #(::koel::Interface::output_ports(
                    self.#members,
                    &::koel::__private::port_name(prefix, #fields),
                );)*
            }

            fn from_leaves(
                prefix: &str,
                leaf: &mut dyn FnMut(&str, usize) -> ::koel::ir::Raw,
            ) -> Self {
                Self {
                    #(#members: <#tys as ::koel::Interface>::from_leaves(
                        &::koel::__private::port_name(prefix, #fields),
                        leaf,
                    ),)*
                }
            }
        }

        impl #impl_g ::koel::Port for #name #ty_g #in_where {
            fn input(name: &str) -> Self {
                Self {
                    #(#members: <#tys as ::koel::Port>::input(
                        &::koel::__private::port_name(name, #fields),
                    ),)*
                }
            }

            fn connect(
                &self,
                name: &str,
                out: &mut ::std::vec::Vec<(::std::string::String, ::koel::ir::Raw)>,
            ) {
                #(::koel::Port::connect(
                    &self.#members,
                    &::koel::__private::port_name(name, #fields),
                    out,
                );)*
            }
        }
    })
}

/// `#[derive(Enum)]` on an enum without payloads lets its variants be used as constants.
///
/// A variant works as a `mux` branch, a `select!` key or value, the right side
/// of a comparison, and in `reset_to` and `Dut::set`. Its value is its Rust
/// discriminant. Using one as a signal narrower than `WIDTH` fails the build.
/// `dut.get("state") == State::Idle` compares a simulated value with a variant.
///
/// Generates `Clone` and `Copy`, so don't derive them again, and `WIDTH`, the
/// number of bits that holds every variant. Also generates `next(s)`, the
/// variant declared after the one in signal `s`. The last variant, and any value
/// that isn't a variant, gives the first.
#[proc_macro_derive(Enum)]
pub fn derive_enum(item: TokenStream) -> TokenStream {
    let input = syn::parse_macro_input!(item as syn::DeriveInput);
    derive_enum_impl(&input)
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

fn derive_enum_impl(input: &syn::DeriveInput) -> syn::Result<TokenStream2> {
    let syn::Data::Enum(data) = &input.data else {
        return Err(Error::new_spanned(
            input,
            "koel: `Enum` can only be derived for enums",
        ));
    };
    if data.variants.is_empty() {
        return Err(Error::new_spanned(
            input,
            "koel: `Enum` needs at least one variant",
        ));
    }
    if let Some(v) = data
        .variants
        .iter()
        .find(|v| !matches!(v.fields, syn::Fields::Unit))
    {
        return Err(Error::new_spanned(
            v,
            "koel: `Enum` variants can't have payloads",
        ));
    }
    let (name, vis) = (&input.ident, &input.vis);
    let variants: Vec<_> = data.variants.iter().map(|v| &v.ident).collect();
    let first = variants[0];
    let (from, to) = (&variants[..variants.len() - 1], &variants[1..]);
    let too_narrow = format!("koel: `{name}` doesn't fit in this signal's width");
    Ok(quote! {
        impl #name {
            /// Bits needed to hold every variant.
            #vis const WIDTH: usize =
                ::koel::__private::enum_width(&[#(#name::#variants as i128),*]);

            /// The variant declared after `s`. The last variant, and any value
            /// that isn't a variant, gives the first.
            #[allow(dead_code)]
            #vis fn next<const __KOEL_W: usize, __KoelD: ::koel::Domain>(
                s: ::koel::Signal<__KOEL_W, __KoelD>,
            ) -> ::koel::Signal<__KOEL_W, __KoelD> {
                ::koel::select(s)
                    #(.on::<{ #name::#from as u64 }>(#name::#to))*
                    .otherwise(#name::#first)
            }
        }

        impl ::core::marker::Copy for #name {}
        impl ::core::clone::Clone for #name {
            fn clone(&self) -> Self {
                *self
            }
        }

        impl<const __KOEL_W: usize, __KoelD: ::koel::Domain>
            ::koel::Operand<::koel::Signal<__KOEL_W, __KoelD>> for #name
        {
            fn into_operand(self) -> ::koel::Signal<__KOEL_W, __KoelD> {
                const { ::core::assert!(#name::WIDTH <= __KOEL_W, #too_narrow) };
                ::koel::Operand::into_operand(self as u64)
            }
        }

        impl ::koel::IntoBits for #name {
            fn into_bits(self) -> ::koel::Bits {
                ::koel::IntoBits::into_bits(self as u64)
            }
        }

        impl ::core::cmp::PartialEq<#name> for ::koel::Logic {
            fn eq(&self, other: &#name) -> bool {
                *self == (*other as u64)
            }
        }
    })
}

/// `select!(sel { key => value, ..., _ => default })` picks a value by the index signal `sel`.
///
/// Builds a tree of 2:1 muxes, one level per bit of `sel`. Keys are integer
/// constants. A duplicate key or a key wider than `sel` fails the build. Without
/// `_ => default`, elaboration panics unless the arms cover every value of `sel`.
#[proc_macro]
pub fn select(item: TokenStream) -> TokenStream {
    select::expand(syn::parse_macro_input!(item as select::Select)).into()
}

/// `when! { condition => value, ..., _ => default }` picks the value of the first
/// true condition, like an `if / else if / else` chain.
///
/// Builds the same hardware as nested `mux` calls, one call per condition.
/// Conditions are `Signal<1>`. Values are anything a `mux` branch takes.
/// `_ => default` is required and comes last.
///
/// Comparison operators aren't rewritten inside a macro, so write
/// `count.eq(9) => 0`, not `count == 9 => 0`.
#[proc_macro]
pub fn when(item: TokenStream) -> TokenStream {
    select::expand_when(syn::parse_macro_input!(item as select::When)).into()
}

/// `cat! { a, b, c }` joins signals, highest bits first, like Verilog `{a, b, c}`.
///
/// All parts must be in one clock domain. A part written `x.bits(hi, lo)` needs no
/// width annotation. The result's width comes from where it is used. Integers have
/// no width, so write `constant::<1, _>(0)`.
///
/// ```ignore
/// let shifted: Signal<8> = cat! { rx, buffer.bits(7, 1) };
/// ```
///
/// # Panics
///
/// At elaboration, if the result's width isn't the sum of the parts' widths, or a
/// `bits(hi, lo)` part is out of range.
#[proc_macro]
pub fn cat(item: TokenStream) -> TokenStream {
    let parts = syn::parse_macro_input!(item with Punctuated::<Expr, Token![,]>::parse_terminated);
    cat::expand(parts)
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

/// `#[derive(Domain)]` on a unit struct marks it as a clock domain.
#[proc_macro_derive(Domain)]
pub fn derive_domain(item: TokenStream) -> TokenStream {
    let input = syn::parse_macro_input!(item as syn::DeriveInput);
    let name = &input.ident;
    let (impl_g, ty_g, where_g) = input.generics.split_for_impl();
    quote!(impl #impl_g ::koel::Domain for #name #ty_g #where_g {}).into()
}

/// Typed ports for a Verilog module that koel instantiates but never defines,
/// such as an SRAM hard macro.
///
/// ```ignore
/// koel::extern_module! {
///     /// 1024 x 16 SRAM macro.
///     pub mod sram {
///         files: ["pdk/RM_IHPSG13_1P_1024x16_c2_bm_bist.v", "pdk/RM_IHPSG13_1P_core_behavioral_bm_bist.v"],
///         module: "RM_IHPSG13_1P_1024x16_c2_bm_bist",
///         clocks: [A_CLK],
///         defines: [FUNCTIONAL],
///     }
/// }
/// // In a module: let out = sram::instance(clk, sram::Inputs { A_MEN: men, .. });
/// ```
///
/// At compile time, yosys reads `files` (relative to the crate's `Cargo.toml`)
/// with `defines` set and lists `module`'s ports, with parameters at their
/// defaults. The macro generates `Inputs` (every input and inout except `clocks`),
/// `Outputs`, and `instance(clocks.., inputs) -> Outputs`. Input clocks
/// and data ports share one clock domain. The inouts share their own, which may be `Async`.
///
/// `clocks` lists 1-bit inputs and outputs. An output clock, such as a PLL's, is a
/// `Clock` field of `Outputs` in a domain of its own. Name that domain where you
/// take the clock: `let fast: Clock<Fast> = pll.clk_out;`.
///
/// Generated Verilog holds a plain instance of `module` and no definition, so
/// synthesis picks up the real cell. Simulators also read `files`, with
/// `defines` set, as the behavioral model. A simulator gets every extern
/// module's defines at once, for all files.
///
/// koel can't see inside the module. It treats every output as registered,
/// so it neither checks for a combinational loop through the module nor knows
/// its read latency; check the cell's datasheet.
#[proc_macro]
pub fn extern_module(item: TokenStream) -> TokenStream {
    extern_module::expand(syn::parse_macro_input!(item as extern_module::ExternModule))
        .unwrap_or_else(Error::into_compile_error)
        .into()
}
