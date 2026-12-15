//! `select!(sel { key => value, ..., _ => default })`.

use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::parse::{Parse, ParseStream};
use syn::{Error, Expr, Token, braced};

pub struct Select {
    sel: Expr,
    arms: Vec<(Expr, Expr)>,
    default: Option<Expr>,
}

impl Parse for Select {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        // Without this, `op { .. }` parses as a struct literal.
        let sel = Expr::parse_without_eager_brace(input)?;
        let body;
        braced!(body in input);
        let (mut arms, mut default) = (Vec::new(), None);
        while !body.is_empty() {
            if default.is_some() {
                return Err(body.error("koel: `_ => default` must be the last arm"));
            }
            let wild = body.peek(Token![_]);
            let key = if wild {
                body.parse::<Token![_]>()?;
                None
            } else {
                Some(body.parse::<Expr>()?)
            };
            body.parse::<Token![=>]>()?;
            let value: Expr = body.parse()?;
            match key {
                Some(k) => arms.push((k, value)),
                None => default = Some(value),
            }
            if !body.is_empty() {
                body.parse::<Token![,]>()?;
            }
        }
        if arms.is_empty() && default.is_none() {
            return Err(Error::new_spanned(
                &sel,
                "koel: select! needs at least one arm",
            ));
        }
        Ok(Select { sel, arms, default })
    }
}

pub fn expand(s: Select) -> TokenStream2 {
    let sel = &s.sel;
    let keys: Vec<_> = s.arms.iter().map(|(k, _)| quote!(((#k) as u64))).collect();
    let values = s.arms.iter().map(|(_, v)| v);
    let finish = match &s.default {
        Some(d) => quote!(.otherwise(#d)),
        None => quote!(.all()),
    };
    quote! {{
        const { ::koel::__private::assert_unique_keys(&[#(#keys),*]) };
        ::koel::select(#sel) #(.on::<{ #keys }>(#values))* #finish
    }}
}
