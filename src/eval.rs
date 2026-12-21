use std::rc::Rc;

use serde::Serialize;

use crate::ast::{Expr, ExprKind};
use crate::parser;
use crate::span::{Span, WispError};
use crate::value::{Closure, Environment, MacroClosure, Native, Value, quote_expr, value_to_expr};

const MAX_EVAL_STEPS: usize = 1_000_000;
const MAX_TRACE_EVENTS: usize = 10_000;

#[derive(Clone, Debug, Serialize)]
pub struct TraceEvent {
    pub step: usize,
    pub expression: String,
    pub line: usize,
    pub column: usize,
    pub environment: Vec<BindingSnapshot>,
    pub call_stack: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct BindingSnapshot {
    pub name: String,
    pub value: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct RunResult {
    pub value: Option<String>,
    pub output: Vec<String>,
    pub error: Option<String>,
    pub trace: Vec<TraceEvent>,
}

pub struct Interpreter {
    global: Environment,
    trace_enabled: bool,
    steps: usize,
    trace: Vec<TraceEvent>,
    call_stack: Vec<String>,
    output: Vec<String>,
}

impl Default for Interpreter {
    fn default() -> Self {
        Self::new(false)
    }
}

impl Interpreter {
    pub fn new(trace_enabled: bool) -> Self {
        let global = Environment::new();
        for (name, native) in [
            ("+", Native::Add),
            ("-", Native::Subtract),
            ("*", Native::Multiply),
            ("/", Native::Divide),
            ("=", Native::Equal),
            ("<", Native::Less),
            ("<=", Native::LessEqual),
            (">", Native::Greater),
            (">=", Native::GreaterEqual),
            ("not", Native::Not),
            ("list", Native::List),
            ("cons", Native::Cons),
            ("car", Native::Car),
            ("cdr", Native::Cdr),
            ("length", Native::Length),
            ("str", Native::Str),
            ("print", Native::Print),
        ] {
            global.define(name, Value::Native(native));
        }
        Self {
            global,
            trace_enabled,
            steps: 0,
            trace: Vec::new(),
            call_stack: Vec::new(),
            output: Vec::new(),
        }
    }

    pub fn eval_source(&mut self, source: &str) -> Result<Value, WispError> {
        self.steps = 0;
        self.trace.clear();
        self.call_stack.clear();
        self.output.clear();
        let forms = parser::parse(source)?;
        self.eval_sequence(&forms, self.global.clone())
    }

    pub fn run(&mut self, source: &str) -> RunResult {
        let result = self.eval_source(source);
        let output = std::mem::take(&mut self.output);
        let trace = std::mem::take(&mut self.trace);
        match result {
            Ok(value) => RunResult {
                value: Some(value.to_string()),
                output,
                error: None,
                trace,
            },
            Err(error) => RunResult {
                value: None,
                output,
                error: Some(error.to_string()),
                trace,
            },
        }
    }

    fn eval_sequence(
        &mut self,
        expressions: &[Expr],
        env: Environment,
    ) -> Result<Value, WispError> {
        if expressions.is_empty() {
            return Ok(Value::Bool(false));
        }
        for expression in &expressions[..expressions.len() - 1] {
            self.eval(expression, env.clone())?;
        }
        self.eval(expressions.last().expect("non-empty sequence"), env)
    }

    fn eval(&mut self, expression: &Expr, mut env: Environment) -> Result<Value, WispError> {
        let stack_base = self.call_stack.len();
        let mut active_call = false;
        let mut current = expression.clone();
        let result = loop {
            self.steps += 1;
            if self.steps > MAX_EVAL_STEPS {
                break Err(WispError::new("evaluation step limit exceeded").at(current.span));
            }
            if self.trace_enabled && self.trace.len() < MAX_TRACE_EVENTS {
                self.trace.push(self.snapshot(&current, &env));
            }

            match &current.kind {
                ExprKind::Number(number) => break Ok(Value::Number(*number)),
                ExprKind::Bool(value) => break Ok(Value::Bool(*value)),
                ExprKind::String(value) => break Ok(Value::String(value.clone())),
                ExprKind::Symbol(name) => match env.get(name) {
                    Some(value) => break Ok(value),
                    None => break Err(WispError::new(format!("undefined name `{name}`"))),
                },
                ExprKind::List(items) if items.is_empty() => break Ok(Value::Bool(false)),
                ExprKind::List(items) => {
                    if let ExprKind::Symbol(name) = &items[0].kind {
                        if let Some(Value::Macro(macro_closure)) = env.get(name) {
                            match self.expand_macro(&macro_closure, &items[1..], &env) {
                                Ok(mut expansion) => {
                                    if matches!(expansion.kind, ExprKind::List(_)) {
                                        expansion.span = current.span;
                                    }
                                    current = expansion;
                                    continue;
                                }
                                Err(error) => break Err(error.at(current.span)),
                            }
                        }
                    }

                    if let Some(result) = self.eval_special_form(items, &env)? {
                        match result {
                            Special::Value(value) => break Ok(value),
                            Special::Tail(next, next_env) => {
                                current = next;
                                env = next_env;
                                continue;
                            }
                        }
                    }

                    let function = self.eval(&items[0], env.clone())?;
                    let mut arguments = Vec::with_capacity(items.len().saturating_sub(1));
                    for argument in &items[1..] {
                        arguments.push(self.eval(argument, env.clone())?);
                    }
                    match function {
                        Value::Closure(closure) => {
                            if closure.params.len() != arguments.len() {
                                break Err(WispError::new(format!(
                                    "{} expects {} argument{}, got {}",
                                    closure.name.borrow(),
                                    closure.params.len(),
                                    if closure.params.len() == 1 { "" } else { "s" },
                                    arguments.len()
                                )));
                            }
                            let frame = Environment::child(closure.env.clone());
                            for (name, value) in closure.params.iter().zip(arguments) {
                                frame.define(name, value);
                            }
                            if active_call {
                                if let Some(last) = self.call_stack.last_mut() {
                                    *last = closure.name.borrow().clone();
                                }
                            } else {
                                self.call_stack.push(closure.name.borrow().clone());
                                active_call = true;
                            }
                            env = frame;
                            let body = &closure.body;
                            if body.is_empty() {
                                break Ok(Value::Bool(false));
                            }
                            for expression in &body[..body.len() - 1] {
                                self.eval(expression, env.clone())?;
                            }
                            current = body.last().expect("non-empty body").clone();
                        }
                        Value::Native(native) => match self.apply_native(native, &arguments) {
                            Ok(value) => break Ok(value),
                            Err(error) => break Err(error),
                        },
                        other => {
                            break Err(WispError::new(format!(
                                "cannot call a {}",
                                other.type_name()
                            )));
                        }
                    }
                }
            }
        };
        self.call_stack.truncate(stack_base);
        result.map_err(|error| error.at(current.span))
    }

    fn eval_special_form(
        &mut self,
        items: &[Expr],
        env: &Environment,
    ) -> Result<Option<Special>, WispError> {
        let Some(ExprKind::Symbol(name)) = items.first().map(|item| &item.kind) else {
            return Ok(None);
        };
        let args = &items[1..];
        match name.as_str() {
            "quote" => {
                expect_arity("quote", args, 1)?;
                Ok(Some(Special::Value(quote_expr(&args[0]))))
            }
            "if" => {
                if !(2..=3).contains(&args.len()) {
                    return Err(arity_error("if", "2 or 3", args.len()));
                }
                let condition = self.eval(&args[0], env.clone())?;
                let branch = if condition.truthy() {
                    Some(args[1].clone())
                } else {
                    args.get(2).cloned()
                };
                match branch {
                    Some(branch) => Ok(Some(Special::Tail(branch, env.clone()))),
                    None => Ok(Some(Special::Value(Value::Bool(false)))),
                }
            }
            "begin" => {
                if args.is_empty() {
                    return Ok(Some(Special::Value(Value::Bool(false))));
                }
                for expression in &args[..args.len() - 1] {
                    self.eval(expression, env.clone())?;
                }
                Ok(Some(Special::Tail(
                    args.last().expect("non-empty sequence").clone(),
                    env.clone(),
                )))
            }
            "lambda" => {
                if args.len() < 2 {
                    return Err(arity_error(
                        "lambda",
                        "a parameter list and body",
                        args.len(),
                    ));
                }
                let params = parse_params(&args[0])?;
                Ok(Some(Special::Value(Value::Closure(Rc::new(Closure {
                    params,
                    body: args[1..].to_vec(),
                    env: env.clone(),
                    name: std::cell::RefCell::new("<lambda>".to_owned()),
                })))))
            }
            "define" => {
                if args.len() < 2 {
                    return Err(arity_error("define", "a name and value", args.len()));
                }
                if let ExprKind::List(signature) = &args[0].kind {
                    if signature.is_empty() {
                        return Err(WispError::new("function definition needs a name"));
                    }
                    let ExprKind::Symbol(function_name) = &signature[0].kind else {
                        return Err(WispError::new("function name must be a symbol"));
                    };
                    let params = parse_params(&Expr::list(signature[1..].to_vec(), args[0].span))?;
                    let closure = Value::Closure(Rc::new(Closure {
                        params,
                        body: args[1..].to_vec(),
                        env: env.clone(),
                        name: std::cell::RefCell::new(function_name.clone()),
                    }));
                    env.define(function_name, closure);
                    return Ok(Some(Special::Value(Value::Bool(false))));
                }
                if args.len() != 2 {
                    return Err(arity_error("define", "a name and one value", args.len()));
                }
                let ExprKind::Symbol(variable_name) = &args[0].kind else {
                    return Err(WispError::new("defined name must be a symbol"));
                };
                let value = self.eval(&args[1], env.clone())?;
                value.set_closure_name(variable_name);
                env.define(variable_name, value);
                Ok(Some(Special::Value(Value::Bool(false))))
            }
            "set!" => {
                expect_arity("set!", args, 2)?;
                let ExprKind::Symbol(variable_name) = &args[0].kind else {
                    return Err(WispError::new("set! name must be a symbol"));
                };
                let value = self.eval(&args[1], env.clone())?;
                env.set(variable_name, value)?;
                Ok(Some(Special::Value(Value::Bool(false))))
            }
            "let" => {
                if args.len() < 2 {
                    return Err(arity_error("let", "bindings and a body", args.len()));
                }
                let ExprKind::List(bindings) = &args[0].kind else {
                    return Err(WispError::new("let bindings must be a list"));
                };
                let mut values = Vec::with_capacity(bindings.len());
                for binding in bindings {
                    let ExprKind::List(pair) = &binding.kind else {
                        return Err(WispError::new("each let binding must be (name value)")
                            .at(binding.span));
                    };
                    if pair.len() != 2 {
                        return Err(WispError::new("each let binding needs a name and value")
                            .at(binding.span));
                    }
                    let ExprKind::Symbol(binding_name) = &pair[0].kind else {
                        return Err(
                            WispError::new("let binding name must be a symbol").at(pair[0].span)
                        );
                    };
                    values.push((binding_name.clone(), self.eval(&pair[1], env.clone())?));
                }
                let local = Environment::child(env.clone());
                for (binding_name, value) in values {
                    local.define(binding_name, value);
                }
                for expression in &args[1..args.len() - 1] {
                    self.eval(expression, local.clone())?;
                }
                Ok(Some(Special::Tail(
                    args.last().expect("non-empty body").clone(),
                    local,
                )))
            }
            "defmacro" => {
                if args.len() < 2 {
                    return Err(arity_error("defmacro", "a signature and body", args.len()));
                }
                let (macro_name, params, body) = match &args[0].kind {
                    ExprKind::List(signature) if !signature.is_empty() => {
                        let ExprKind::Symbol(macro_name) = &signature[0].kind else {
                            return Err(WispError::new("macro name must be a symbol"));
                        };
                        (
                            macro_name.clone(),
                            parse_params(&Expr::list(signature[1..].to_vec(), args[0].span))?,
                            args[1..].to_vec(),
                        )
                    }
                    ExprKind::Symbol(macro_name) if args.len() >= 3 => (
                        macro_name.clone(),
                        parse_params(&args[1])?,
                        args[2..].to_vec(),
                    ),
                    _ => {
                        return Err(WispError::new(
                            "defmacro expects (name params...) followed by a body",
                        ));
                    }
                };
                env.define(
                    &macro_name,
                    Value::Macro(Rc::new(MacroClosure {
                        params,
                        body,
                        env: env.clone(),
                        name: macro_name.clone(),
                    })),
                );
                Ok(Some(Special::Value(Value::Bool(false))))
            }
            "and" => {
                let mut result = Value::Bool(true);
                for expression in args {
                    result = self.eval(expression, env.clone())?;
                    if !result.truthy() {
                        break;
                    }
                }
                Ok(Some(Special::Value(result)))
            }
            "or" => {
                for expression in args {
                    let result = self.eval(expression, env.clone())?;
                    if result.truthy() {
                        return Ok(Some(Special::Value(result)));
                    }
                }
                Ok(Some(Special::Value(Value::Bool(false))))
            }
            _ => Ok(None),
        }
    }

    fn expand_macro(
        &mut self,
        macro_closure: &MacroClosure,
        arguments: &[Expr],
        call_env: &Environment,
    ) -> Result<Expr, WispError> {
        if macro_closure.params.len() != arguments.len() {
            return Err(arity_error(
                &macro_closure.name,
                &macro_closure.params.len().to_string(),
                arguments.len(),
            ));
        }
        let frame = Environment::child(macro_closure.env.clone());
        for (name, expression) in macro_closure.params.iter().zip(arguments) {
            frame.define(name, Value::Syntax(Box::new(expression.clone())));
        }
        let expanded = self.eval_sequence(&macro_closure.body, frame)?;
        let mut expression = value_to_expr(&expanded)?;
        if expression.span == Span::default() {
            expression.span = call_env
                .visible_bindings()
                .first()
                .map(|_| Span::default())
                .unwrap_or_default();
        }
        Ok(expression)
    }

    fn apply_native(&mut self, native: Native, args: &[Value]) -> Result<Value, WispError> {
        match native {
            Native::Add => {
                let mut result = 0.0;
                for value in args {
                    result += value.as_number()?;
                }
                Ok(Value::Number(result))
            }
            Native::Subtract => {
                if args.is_empty() {
                    return Err(arity_error("-", "at least 1", 0));
                }
                let first = args[0].as_number()?;
                if args.len() == 1 {
                    return Ok(Value::Number(-first));
                }
                let result = args[1..].iter().try_fold(first, |value, item| {
                    Ok::<_, WispError>(value - item.as_number()?)
                })?;
                Ok(Value::Number(result))
            }
            Native::Multiply => {
                let mut result = 1.0;
                for value in args {
                    result *= value.as_number()?;
                }
                Ok(Value::Number(result))
            }
            Native::Divide => {
                if args.is_empty() {
                    return Err(arity_error("/", "at least 1", 0));
                }
                let first = args[0].as_number()?;
                if args.len() == 1 {
                    if first == 0.0 {
                        return Err(WispError::new("division by zero"));
                    }
                    return Ok(Value::Number(1.0 / first));
                }
                let result = args[1..].iter().try_fold(first, |value, item| {
                    let divisor = item.as_number()?;
                    if divisor == 0.0 {
                        Err(WispError::new("division by zero"))
                    } else {
                        Ok(value / divisor)
                    }
                })?;
                Ok(Value::Number(result))
            }
            Native::Equal
            | Native::Less
            | Native::LessEqual
            | Native::Greater
            | Native::GreaterEqual => {
                if args.len() < 2 {
                    return Err(arity_error("comparison", "at least 2", args.len()));
                }
                let numbers = args
                    .iter()
                    .map(Value::as_number)
                    .collect::<Result<Vec<_>, _>>()?;
                let matches = numbers.windows(2).all(|pair| match native {
                    Native::Equal => pair[0] == pair[1],
                    Native::Less => pair[0] < pair[1],
                    Native::LessEqual => pair[0] <= pair[1],
                    Native::Greater => pair[0] > pair[1],
                    Native::GreaterEqual => pair[0] >= pair[1],
                    _ => unreachable!(),
                });
                Ok(Value::Bool(matches))
            }
            Native::Not => {
                expect_value_arity("not", args, 1)?;
                Ok(Value::Bool(!args[0].truthy()))
            }
            Native::List => Ok(Value::List(args.to_vec())),
            Native::Cons => {
                expect_value_arity("cons", args, 2)?;
                let Value::List(tail) = &args[1] else {
                    return Err(WispError::new("cons expects a list as its second argument"));
                };
                let mut result = Vec::with_capacity(tail.len() + 1);
                result.push(args[0].clone());
                result.extend(tail.iter().cloned());
                Ok(Value::List(result))
            }
            Native::Car | Native::Cdr => {
                expect_value_arity(
                    if matches!(native, Native::Car) {
                        "car"
                    } else {
                        "cdr"
                    },
                    args,
                    1,
                )?;
                let Value::List(items) = &args[0] else {
                    return Err(WispError::new("list operation expects a list"));
                };
                if matches!(native, Native::Car) {
                    Ok(items.first().cloned().unwrap_or(Value::Bool(false)))
                } else {
                    Ok(Value::List(items.get(1..).unwrap_or_default().to_vec()))
                }
            }
            Native::Length => {
                expect_value_arity("length", args, 1)?;
                let length = match &args[0] {
                    Value::List(items) => items.len(),
                    Value::String(value) => value.chars().count(),
                    other => {
                        return Err(WispError::new(format!(
                            "length expects a list or string, got {}",
                            other.type_name()
                        )));
                    }
                };
                Ok(Value::Number(length as f64))
            }
            Native::Str => Ok(Value::String(
                args.iter().map(Value::display_raw).collect::<String>(),
            )),
            Native::Print => {
                self.output.push(
                    args.iter()
                        .map(Value::display_raw)
                        .collect::<Vec<_>>()
                        .join(" "),
                );
                Ok(Value::Bool(false))
            }
        }
    }

    fn snapshot(&self, expression: &Expr, env: &Environment) -> TraceEvent {
        TraceEvent {
            step: self.steps,
            expression: expression.to_string(),
            line: expression.span.line,
            column: expression.span.column,
            environment: env
                .visible_bindings()
                .into_iter()
                .map(|(name, value)| BindingSnapshot { name, value })
                .collect(),
            call_stack: self.call_stack.clone(),
        }
    }
}

enum Special {
    Value(Value),
    Tail(Expr, Environment),
}

fn parse_params(expression: &Expr) -> Result<Vec<String>, WispError> {
    let ExprKind::List(items) = &expression.kind else {
        return Err(WispError::new("parameter list must be a list").at(expression.span));
    };
    let mut params = Vec::with_capacity(items.len());
    for item in items {
        let ExprKind::Symbol(name) = &item.kind else {
            return Err(WispError::new("parameter name must be a symbol").at(item.span));
        };
        if params.contains(name) {
            return Err(WispError::new(format!("duplicate parameter `{name}`")).at(item.span));
        }
        params.push(name.clone());
    }
    Ok(params)
}

fn expect_arity(name: &str, args: &[Expr], count: usize) -> Result<(), WispError> {
    if args.len() == count {
        Ok(())
    } else {
        Err(arity_error(name, &count.to_string(), args.len()))
    }
}

fn expect_value_arity(name: &str, args: &[Value], count: usize) -> Result<(), WispError> {
    if args.len() == count {
        Ok(())
    } else {
        Err(arity_error(name, &count.to_string(), args.len()))
    }
}

fn arity_error(name: &str, expected: &str, actual: usize) -> WispError {
    WispError::new(format!("{name} expects {expected} arguments, got {actual}"))
}

pub fn run_with_trace(source: &str) -> RunResult {
    let mut interpreter = Interpreter::new(true);
    let mut result = interpreter.run(source);
    if result.trace.len() == MAX_TRACE_EVENTS {
        result.error = Some(format!(
            "{}{}",
            result
                .error
                .map(|error| format!("{error}; "))
                .unwrap_or_default(),
            "trace stopped after 10,000 steps"
        ));
    }
    result
}

#[cfg(test)]
mod tests {
    use super::{Interpreter, run_with_trace};
    use crate::span::WispError;

    fn eval(source: &str) -> Result<String, WispError> {
        Interpreter::default()
            .eval_source(source)
            .map(|value| value.to_string())
    }

    #[test]
    fn arithmetic_and_lists_work() {
        assert_eq!(eval("(+ 2 (* 3 4))").unwrap(), "14");
        assert_eq!(eval("(car (cdr '(1 2 3)))").unwrap(), "2");
        assert_eq!(eval("(length \"wisp\")").unwrap(), "4");
    }

    #[test]
    fn closures_capture_their_lexical_environment() {
        let source = "(define (make-adder n) (lambda (x) (+ n x)))\n(define add-seven (make-adder 7))\n(add-seven 5)";
        assert_eq!(eval(source).unwrap(), "12");
    }

    #[test]
    fn function_style_macros_receive_unquoted_syntax() {
        let source =
            "(defmacro (when test body) (list 'if test body nil))\n(when (> 4 3) (+ 10 5))";
        assert_eq!(eval(source).unwrap(), "15");
    }

    #[test]
    fn tail_calls_handle_large_loops_without_growing_the_native_stack() {
        let source = "(define (count n total) (if (= n 0) total (count (- n 1) (+ total 1)))) (count 30000 0)";
        assert_eq!(eval(source).unwrap(), "30000");
    }

    #[test]
    fn errors_include_the_source_location() {
        let error = eval("(+ 1\n   missing)").unwrap_err();
        assert_eq!(error.span.unwrap().line, 2);
        assert!(error.to_string().contains("2:4"));
    }

    #[test]
    fn trace_has_expression_environment_and_call_stack() {
        let result = run_with_trace("(define (twice x) (+ x x))\n(twice 9)");
        assert!(result.error.is_none());
        assert_eq!(result.value.as_deref(), Some("18"));
        assert!(
            result
                .trace
                .iter()
                .any(|event| event.call_stack.contains(&"twice".to_owned()))
        );
        assert!(
            result
                .trace
                .iter()
                .any(|event| event.environment.iter().any(|binding| binding.name == "x"))
        );
    }

    #[test]
    fn print_is_captured_for_browser_output() {
        let result = run_with_trace("(print \"hello\" (+ 1 2))");
        assert_eq!(result.output, vec!["hello 3"]);
    }
}
