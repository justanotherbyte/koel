use quote::format_ident;
use syn::spanned::Spanned;
use syn::visit_mut::{self, VisitMut};
use syn::{BinOp, Expr, ExprLit, ExprMethodCall, Lit, parse_quote_spanned};

/// Rewrites comparisons, and `.bits(hi, lo)` with literal bounds, so Rust can type them.
pub(super) struct Comparisons;

impl VisitMut for Comparisons {
    fn visit_expr_mut(&mut self, expr: &mut Expr) {
        // Method dispatch isn't const. Only the value of [value; len] is runtime.
        match expr {
            Expr::Const(_) => return,
            Expr::Repeat(repeat) => return self.visit_expr_mut(&mut repeat.expr),
            _ => visit_mut::visit_expr_mut(self, expr),
        }
        if let Expr::MethodCall(call) = expr
            && let Some((hi, lo)) = literal_bits(call)
        {
            let ordered = hi >= lo;
            let width = hi.saturating_add(1).saturating_sub(lo);
            let attrs = std::mem::take(&mut call.attrs);
            // A plain block would drop temporaries that the result may borrow from.
            *expr = parse_quote_spanned!(call.method.span()=> #(#attrs)*
                match ::koel::__private::Slice::<#width, #ordered, _>(#call) {
                    __koel_slice => {
                        #[allow(unused_imports)]
                        use ::koel::__private::SliceAny as _;
                        __koel_slice.__koel_sized()
                    }
                }
            );
            return;
        }
        let Expr::Binary(binary) = expr else { return };
        let op = match binary.op {
            BinOp::Eq(_) => "eq",
            BinOp::Ne(_) => "ne",
            BinOp::Lt(_) => "lt",
            BinOp::Le(_) => "le",
            BinOp::Gt(_) => "gt",
            BinOp::Ge(_) => "ge",
            _ => return,
        };
        let span = binary.op.span();
        let method = format_ident!("__koel_{op}", span = span);
        let (attrs, lhs, rhs) = (&binary.attrs, &binary.left, &binary.right);
        *expr = parse_quote_spanned!(span=> #(#attrs)* {
            #[allow(unused_imports)]
            use ::koel::__private::HardwareCmp as _;
            (&::koel::__private::Cmp(&(#lhs), &(#rhs))).#method()
        });
    }

    fn visit_type_mut(&mut self, _: &mut syn::Type) {}
    fn visit_generic_argument_mut(&mut self, _: &mut syn::GenericArgument) {}
    fn visit_item_mut(&mut self, _: &mut syn::Item) {}
}

/// The bounds of `x.bits(7, 0)`. `None` with a turbofish or other arguments.
fn literal_bits(call: &ExprMethodCall) -> Option<(usize, usize)> {
    if call.method != "bits" || call.turbofish.is_some() || call.args.len() != 2 {
        return None;
    }
    let literal = |arg: &Expr| match arg {
        Expr::Lit(ExprLit {
            lit: Lit::Int(i), ..
        }) => i.base10_parse().ok(),
        _ => None,
    };
    Some((literal(&call.args[0])?, literal(&call.args[1])?))
}
