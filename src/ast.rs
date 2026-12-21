use std::fmt;

use crate::span::Span;

#[derive(Clone, Debug, PartialEq)]
pub struct Expr {
    pub kind: ExprKind,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ExprKind {
    Number(f64),
    Bool(bool),
    String(String),
    Symbol(String),
    List(Vec<Expr>),
}

impl Expr {
    pub fn symbol(name: impl Into<String>, span: Span) -> Self {
        Self {
            kind: ExprKind::Symbol(name.into()),
            span,
        }
    }

    pub fn list(items: Vec<Self>, span: Span) -> Self {
        Self {
            kind: ExprKind::List(items),
            span,
        }
    }
}

impl fmt::Display for Expr {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.kind {
            ExprKind::Number(number) => {
                if number.fract() == 0.0 {
                    write!(formatter, "{number:.0}")
                } else {
                    write!(formatter, "{number}")
                }
            }
            ExprKind::Bool(value) => write!(formatter, "{value}"),
            ExprKind::String(value) => write!(formatter, "\"{}\"", value.escape_default()),
            ExprKind::Symbol(name) => formatter.write_str(name),
            ExprKind::List(items) => {
                formatter.write_str("(")?;
                for (index, item) in items.iter().enumerate() {
                    if index > 0 {
                        formatter.write_str(" ")?;
                    }
                    write!(formatter, "{item}")?;
                }
                formatter.write_str(")")
            }
        }
    }
}
