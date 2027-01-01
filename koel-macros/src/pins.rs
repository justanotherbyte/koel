//! `#[koel::pins]`.

use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::ext::IdentExt;
use syn::visit_mut::{self, VisitMut};
use syn::{Error, Expr, ExprLit, Fields, GenericArgument, ItemStruct, Lit, Path, parse_quote};

pub fn expand(module: Option<Path>, mut item: ItemStruct) -> syn::Result<TokenStream2> {
    if !item.generics.params.is_empty() {
        return Err(Error::new_spanned(
            &item.generics,
            "koel: a pin map can't be generic",
        ));
    }
    if !matches!(&item.fields, Fields::Named(f) if !f.named.is_empty()) {
        return Err(Error::new_spanned(
            &item,
            "koel: a pin map is a struct with one named field per port",
        ));
    }
    Locations.visit_item_struct_mut(&mut item);

    let (name, vis) = (&item.ident, &item.vis);
    let idents = item.fields.iter().filter_map(|f| f.ident.as_ref());
    let fields: Vec<String> = idents.map(|i| i.unraw().to_string()).collect();
    let tys: Vec<_> = item.fields.iter().map(|f| &f.ty).collect();
    let (first, rest) = (tys[0], &tys[1..]);

    let checked = module.map(|mut module| {
        let args = module
            .segments
            .last_mut()
            .map(|s| std::mem::take(&mut s.arguments));
        let turbofish = match args {
            Some(syn::PathArguments::AngleBracketed(a)) => {
                let args = a.args;
                quote!(::<#args>)
            }
            _ => quote!(),
        };
        quote! {
            impl #name {
                /// Elaborate the module this pin map was checked against.
                #[allow(dead_code)]
                #vis fn circuit() -> ::koel::Circuit {
                    let circuit = #module::circuit #turbofish ();
                    ::koel::pins::check_circuit::<Self>(&circuit);
                    circuit
                }

                /// Elaborate the same module into one circuit per module, children first.
                #[allow(dead_code)]
                #vis fn modules() -> ::std::vec::Vec<::koel::Circuit> {
                    let modules = #module::modules #turbofish ();
                    // The top module is last.
                    if let ::std::option::Option::Some(top) = modules.last() {
                        ::koel::pins::check_circuit::<Self>(top);
                    }
                    modules
                }
            }

            const _: () = ::koel::pins::check(
                &#module::__koel_ports #turbofish (),
                <#name as ::koel::pins::PinMap>::PADS,
            );
        }
    });

    Ok(quote! {
        // Only the types of the fields are used.
        #[allow(dead_code)]
        #item

        impl ::koel::pins::PinMap for #name
        where
            #(for<'__koel> #rest: ::koel::pins::PinMap<
                Vendor = <#first as ::koel::pins::PinMap>::Vendor,
            >,)*
        {
            type Vendor = <#first as ::koel::pins::PinMap>::Vendor;
            const PADS: ::koel::pins::Pads = ::koel::pins::Pads::Group(
                &[#((#fields, <#tys as ::koel::pins::PinMap>::PADS)),*],
            );
        }

        #checked
    })
}

/// Rewrites `Pin<"E3">` to `Pin<{ ::koel::pins::loc("E3") }>`.
struct Locations;

impl VisitMut for Locations {
    fn visit_generic_argument_mut(&mut self, arg: &mut GenericArgument) {
        if let GenericArgument::Const(Expr::Lit(ExprLit {
            lit: Lit::Str(s), ..
        })) = arg
        {
            *arg = parse_quote!({ ::koel::pins::loc(#s) });
        }
        visit_mut::visit_generic_argument_mut(self, arg);
    }
}
