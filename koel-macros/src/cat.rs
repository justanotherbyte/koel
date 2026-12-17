//! `cat! { hi, ..., lo }`.

use proc_macro2::TokenStream as TokenStream2;
use quote::{format_ident, quote};
use syn::punctuated::Punctuated;
use syn::{Error, Expr, Token};

pub fn expand(parts: Punctuated<Expr, Token![,]>) -> syn::Result<TokenStream2> {
    if parts.is_empty() {
        return Err(Error::new(
            proc_macro2::Span::call_site(),
            "koel: cat! needs at least one signal",
        ));
    }
    let parts = parts.into_iter().map(|e| match e {
        // Rust can't infer `N` in `x.bits(7, 0)` here, so take the width from the arguments.
        Expr::MethodCall(mut call)
            if call.method == "bits" && call.turbofish.is_none() && call.args.len() == 2 =>
        {
            call.method = format_ident!("__koel_slice", span = call.method.span());
            quote!(#call)
        }
        e => quote!(::koel::__private::Part::new(#e)),
    });
    Ok(quote!(::koel::__private::cat_parts([#(#parts),*])))
}
