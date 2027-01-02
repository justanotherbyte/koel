//! `select!(sel { key => value, ..., _ => default })` and
//! `when! { condition => value, ..., _ => default }`.

use proc_macro2::TokenStream as TokenStream2;
use quote::{ToTokens, quote};
use syn::parse::{Parse, ParseStream};
use syn::{Error, Expr, Token, braced};

/// `key => value, ..., _ => default`.
struct Arms {
    arms: Vec<(Expr, Expr)>,
    default: Option<Expr>,
}

impl Parse for Arms {
    fn parse(body: ParseStream) -> syn::Result<Self> {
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
        Ok(Arms { arms, default })
    }
}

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
        let Arms { arms, default } = body.parse()?;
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

pub struct When {
    arms: Vec<(Expr, Expr)>,
    default: Expr,
}

impl Parse for When {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let Arms { arms, default } = input.parse()?;
        // `input.error` would add "unexpected end of input".
        let err = |msg| Err(Error::new(input.span(), msg));
        match default {
            None => err("koel: when! needs a final `_ => default` arm"),
            Some(_) if arms.is_empty() => {
                err("koel: when! needs a `condition => value` arm before `_ => default`")
            }
            Some(default) => Ok(When { arms, default }),
        }
    }
}

pub fn expand_when(w: When) -> TokenStream2 {
    let default = w.default.into_token_stream();
    w.arms.iter().rfold(
        default,
        |rest, (cond, value)| quote!(::koel::mux(#cond, #value, #rest)),
    )
}
