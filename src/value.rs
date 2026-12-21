use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt;
use std::rc::Rc;

use crate::ast::{Expr, ExprKind};
use crate::span::WispError;

#[derive(Clone)]
pub enum Value {
    Bool(bool),
    Number(f64),
    String(String),
    Symbol(String),
    List(Vec<Value>),
    Syntax(Box<Expr>),
    Closure(Rc<Closure>),
    Macro(Rc<MacroClosure>),
    Native(Native),
}

pub struct Closure {
    pub params: Vec<String>,
    pub body: Vec<Expr>,
    pub env: Environment,
    pub name: RefCell<String>,
}

pub struct MacroClosure {
    pub params: Vec<String>,
    pub body: Vec<Expr>,
    pub env: Environment,
    pub name: String,
}

#[derive(Clone, Copy, Debug)]
pub enum Native {
    Add,
    Subtract,
    Multiply,
    Divide,
    Equal,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
    Not,
    List,
    Cons,
    Car,
    Cdr,
    Length,
    Str,
    Print,
}

#[derive(Clone, Default)]
pub struct Environment(Rc<RefCell<Frame>>);

#[derive(Default)]
struct Frame {
    bindings: HashMap<String, Value>,
    parent: Option<Environment>,
}

impl Environment {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn child(parent: Environment) -> Self {
        Self(Rc::new(RefCell::new(Frame {
            bindings: HashMap::new(),
            parent: Some(parent),
        })))
    }

    pub fn define(&self, name: impl Into<String>, value: Value) {
        self.0.borrow_mut().bindings.insert(name.into(), value);
    }

    pub fn get(&self, name: &str) -> Option<Value> {
        let parent = {
            let frame = self.0.borrow();
            if let Some(value) = frame.bindings.get(name) {
                return Some(value.clone());
            }
            frame.parent.clone()
        };
        parent.and_then(|environment| environment.get(name))
    }

    pub fn set(&self, name: &str, value: Value) -> Result<(), WispError> {
        let parent = {
            let mut frame = self.0.borrow_mut();
            if frame.bindings.contains_key(name) {
                frame.bindings.insert(name.to_owned(), value);
                return Ok(());
            }
            frame.parent.clone()
        };
        match parent {
            Some(environment) => environment.set(name, value),
            None => Err(WispError::new(format!(
                "cannot set undefined name `{name}`"
            ))),
        }
    }

    pub fn visible_bindings(&self) -> Vec<(String, String)> {
        let mut values = HashMap::new();
        let mut seen = std::collections::HashSet::new();
        let mut cursor = Some(self.clone());
        while let Some(environment) = cursor {
            let frame = environment.0.borrow();
            for (name, value) in &frame.bindings {
                if seen.insert(name.clone()) {
                    values.insert(name.clone(), value.to_string());
                }
            }
            cursor = frame.parent.clone();
        }
        let mut result: Vec<_> = values.into_iter().collect();
        result.sort_by(|left, right| left.0.cmp(&right.0));
        result.truncate(32);
        result
    }
}

impl Value {
    pub fn truthy(&self) -> bool {
        !matches!(self, Self::Bool(false))
    }

    pub fn set_closure_name(&self, name: &str) {
        if let Self::Closure(closure) = self {
            *closure.name.borrow_mut() = name.to_owned();
        }
    }

    pub fn as_number(&self) -> Result<f64, WispError> {
        match self {
            Self::Number(number) => Ok(*number),
            other => Err(WispError::new(format!(
                "expected a number, got {}",
                other.type_name()
            ))),
        }
    }

    pub fn type_name(&self) -> &'static str {
        match self {
            Self::Bool(_) => "boolean",
            Self::Number(_) => "number",
            Self::String(_) => "string",
            Self::Symbol(_) => "symbol",
            Self::List(_) => "list",
            Self::Syntax(_) => "syntax",
            Self::Closure(_) => "function",
            Self::Macro(_) => "macro",
            Self::Native(_) => "function",
        }
    }

    pub fn display_raw(&self) -> String {
        match self {
            Self::String(value) => value.clone(),
            other => other.to_string(),
        }
    }
}

pub fn quote_expr(expression: &Expr) -> Value {
    match &expression.kind {
        ExprKind::Number(number) => Value::Number(*number),
        ExprKind::Bool(value) => Value::Bool(*value),
        ExprKind::String(value) => Value::String(value.clone()),
        ExprKind::Symbol(name) => Value::Symbol(name.clone()),
        ExprKind::List(items) => Value::List(items.iter().map(quote_expr).collect()),
    }
}

pub fn value_to_expr(value: &Value) -> Result<Expr, WispError> {
    let kind = match value {
        Value::Bool(value) => ExprKind::Bool(*value),
        Value::Number(number) => ExprKind::Number(*number),
        Value::String(value) => ExprKind::String(value.clone()),
        Value::Symbol(name) => ExprKind::Symbol(name.clone()),
        Value::List(items) => ExprKind::List(
            items
                .iter()
                .map(value_to_expr)
                .collect::<Result<Vec<_>, _>>()?,
        ),
        Value::Syntax(expression) => return Ok((**expression).clone()),
        other => {
            return Err(WispError::new(format!(
                "a macro must return syntax, got {}",
                other.type_name()
            )));
        }
    };
    Ok(Expr {
        kind,
        span: crate::span::Span::default(),
    })
}

impl fmt::Display for Value {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Bool(true) => formatter.write_str("true"),
            Self::Bool(false) => formatter.write_str("nil"),
            Self::Number(number) => {
                if number.fract() == 0.0 {
                    write!(formatter, "{number:.0}")
                } else {
                    write!(formatter, "{number}")
                }
            }
            Self::String(value) => write!(formatter, "\"{}\"", value.escape_default()),
            Self::Symbol(name) => formatter.write_str(name),
            Self::List(items) => {
                formatter.write_str("(")?;
                for (index, item) in items.iter().enumerate() {
                    if index > 0 {
                        formatter.write_str(" ")?;
                    }
                    write!(formatter, "{item}")?;
                }
                formatter.write_str(")")
            }
            Self::Syntax(expression) => write!(formatter, "{expression}"),
            Self::Closure(closure) => write!(formatter, "#<function {}>", closure.name.borrow()),
            Self::Macro(macro_closure) => write!(formatter, "#<macro {}>", macro_closure.name),
            Self::Native(_) => formatter.write_str("#<native function>"),
        }
    }
}

impl PartialEq for Value {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Bool(left), Self::Bool(right)) => left == right,
            (Self::Number(left), Self::Number(right)) => left == right,
            (Self::String(left), Self::String(right)) => left == right,
            (Self::Symbol(left), Self::Symbol(right)) => left == right,
            (Self::List(left), Self::List(right)) => left == right,
            (Self::Closure(left), Self::Closure(right)) => Rc::ptr_eq(left, right),
            (Self::Macro(left), Self::Macro(right)) => Rc::ptr_eq(left, right),
            (Self::Native(left), Self::Native(right)) => {
                std::mem::discriminant(left) == std::mem::discriminant(right)
            }
            (Self::Syntax(left), Self::Syntax(right)) => left == right,
            _ => false,
        }
    }
}
