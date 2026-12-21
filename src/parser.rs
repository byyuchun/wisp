use crate::ast::{Expr, ExprKind};
use crate::span::{Span, WispError};

#[derive(Clone, Debug, PartialEq)]
enum TokenKind {
    LeftParen,
    RightParen,
    Quote,
    Atom(String),
    String(String),
    End,
}

#[derive(Clone, Debug)]
struct Token {
    kind: TokenKind,
    span: Span,
}

struct Lexer<'a> {
    source: &'a str,
    offset: usize,
    line: usize,
    column: usize,
}

impl<'a> Lexer<'a> {
    fn new(source: &'a str) -> Self {
        Self {
            source,
            offset: 0,
            line: 1,
            column: 1,
        }
    }

    fn peek(&self) -> Option<char> {
        self.source[self.offset..].chars().next()
    }

    fn bump(&mut self) -> Option<char> {
        let character = self.peek()?;
        self.offset += character.len_utf8();
        if character == '\n' {
            self.line += 1;
            self.column = 1;
        } else {
            self.column += 1;
        }
        Some(character)
    }

    fn token(&mut self) -> Result<Token, WispError> {
        loop {
            match self.peek() {
                Some(character) if character.is_whitespace() => {
                    self.bump();
                }
                Some(';') => {
                    while let Some(character) = self.bump() {
                        if character == '\n' {
                            break;
                        }
                    }
                }
                _ => break,
            }
        }

        let start = self.offset;
        let line = self.line;
        let column = self.column;
        let Some(character) = self.bump() else {
            return Ok(Token {
                kind: TokenKind::End,
                span: Span {
                    start,
                    end: start,
                    line,
                    column,
                },
            });
        };

        let kind = match character {
            '(' => TokenKind::LeftParen,
            ')' => TokenKind::RightParen,
            '\'' => TokenKind::Quote,
            '"' => {
                let mut value = String::new();
                loop {
                    match self.bump() {
                        Some('"') => break,
                        Some('\\') => match self.bump() {
                            Some('n') => value.push('\n'),
                            Some('r') => value.push('\r'),
                            Some('t') => value.push('\t'),
                            Some('"') => value.push('"'),
                            Some('\\') => value.push('\\'),
                            Some(other) => {
                                return Err(WispError::new(format!(
                                    "unknown string escape `\\{other}`"
                                ))
                                .at(Span {
                                    start: self.offset.saturating_sub(other.len_utf8() + 1),
                                    end: self.offset,
                                    line: self.line,
                                    column: self.column.saturating_sub(2),
                                }));
                            }
                            None => {
                                return Err(WispError::new("unfinished escape in string").at(
                                    Span {
                                        start,
                                        end: self.offset,
                                        line,
                                        column,
                                    },
                                ));
                            }
                        },
                        Some('\n') | None => {
                            return Err(WispError::new("unterminated string literal").at(Span {
                                start,
                                end: self.offset,
                                line,
                                column,
                            }));
                        }
                        Some(other) => value.push(other),
                    }
                }
                TokenKind::String(value)
            }
            first => {
                let mut atom = String::from(first);
                while let Some(next) = self.peek() {
                    if next.is_whitespace() || matches!(next, '(' | ')' | '\'' | ';') {
                        break;
                    }
                    atom.push(self.bump().expect("peeked character"));
                }
                TokenKind::Atom(atom)
            }
        };

        Ok(Token {
            kind,
            span: Span {
                start,
                end: self.offset,
                line,
                column,
            },
        })
    }
}

struct Parser<'a> {
    lexer: Lexer<'a>,
    lookahead: Token,
}

impl<'a> Parser<'a> {
    fn new(source: &'a str) -> Result<Self, WispError> {
        let mut lexer = Lexer::new(source);
        let lookahead = lexer.token()?;
        Ok(Self { lexer, lookahead })
    }

    fn advance(&mut self) -> Result<Token, WispError> {
        let current = std::mem::replace(
            &mut self.lookahead,
            Token {
                kind: TokenKind::End,
                span: Span::default(),
            },
        );
        self.lookahead = self.lexer.token()?;
        Ok(current)
    }

    fn parse_program(mut self) -> Result<Vec<Expr>, WispError> {
        let mut expressions = Vec::new();
        while self.lookahead.kind != TokenKind::End {
            expressions.push(self.expression()?);
        }
        Ok(expressions)
    }

    fn expression(&mut self) -> Result<Expr, WispError> {
        let token = self.advance()?;
        match token.kind {
            TokenKind::LeftParen => {
                let mut items = Vec::new();
                while self.lookahead.kind != TokenKind::RightParen {
                    if self.lookahead.kind == TokenKind::End {
                        return Err(
                            WispError::new("expected `)` before end of input").at(token.span)
                        );
                    }
                    items.push(self.expression()?);
                }
                let close = self.advance()?;
                Ok(Expr::list(items, token.span.join(close.span)))
            }
            TokenKind::RightParen => Err(WispError::new("unexpected `)`").at(token.span)),
            TokenKind::Quote => {
                if self.lookahead.kind == TokenKind::End {
                    return Err(WispError::new("expected an expression after quote").at(token.span));
                }
                let quoted = self.expression()?;
                let span = token.span.join(quoted.span);
                Ok(Expr::list(
                    vec![Expr::symbol("quote", token.span), quoted],
                    span,
                ))
            }
            TokenKind::String(value) => Ok(Expr {
                kind: ExprKind::String(value),
                span: token.span,
            }),
            TokenKind::Atom(atom) => {
                let kind = match atom.as_str() {
                    "true" => ExprKind::Bool(true),
                    "false" | "nil" => ExprKind::Bool(false),
                    _ => match atom.parse::<f64>() {
                        Ok(number) if number.is_finite() => ExprKind::Number(number),
                        _ => ExprKind::Symbol(atom),
                    },
                };
                Ok(Expr {
                    kind,
                    span: token.span,
                })
            }
            TokenKind::End => Err(WispError::new("unexpected end of input").at(token.span)),
        }
    }
}

pub fn parse(source: &str) -> Result<Vec<Expr>, WispError> {
    Parser::new(source)?.parse_program()
}

#[cfg(test)]
mod tests {
    use super::parse;
    use crate::ast::ExprKind;

    #[test]
    fn parses_comments_quotes_and_nested_lists() {
        let forms = parse("; greeting\n'(hello (world 42))").unwrap();
        assert_eq!(forms[0].to_string(), "(quote (hello (world 42)))");
    }

    #[test]
    fn keeps_line_and_column_for_runtime_expressions() {
        let forms = parse("(+ 1\n   missing)").unwrap();
        let ExprKind::List(items) = &forms[0].kind else {
            panic!("expected list");
        };
        assert_eq!(items[2].span.line, 2);
        assert_eq!(items[2].span.column, 4);
    }

    #[test]
    fn reports_unclosed_forms_at_the_opening_parenthesis() {
        let error = parse("\n(+ 1").unwrap_err();
        assert_eq!(error.span.unwrap().line, 2);
        assert!(error.message.contains("expected `)`"));
    }
}
