use quote::format_ident;
use syn::spanned::Spanned;
use syn::visit_mut::{self, VisitMut};
use syn::{BinOp, Expr, parse_quote_spanned};

pub(super) struct Comparisons;

impl VisitMut for Comparisons {
    fn visit_expr_mut(&mut self, expr: &mut Expr) {
        // Method dispatch isn't const. Only the value of [value; len] is runtime.
        match expr {
            Expr::Const(_) => return,
            Expr::Repeat(repeat) => return self.visit_expr_mut(&mut repeat.expr),
            _ => visit_mut::visit_expr_mut(self, expr),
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
