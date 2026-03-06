use crate::{
    Expression,
    ctx::{Insert, RecExpr, StackedStore},
    error::{Error, Expected, Span},
    parser::lib::{
        Associativity, Binary, Output, ParseContext, Parser, Prefix, Spanned, lexer::Token, never,
    },
    select,
};
use ordered_float::OrderedFloat;

pub mod lib;

pub fn parse(
    input: &str,
    source: &'static str,
) -> Result<RecExpr<Expression, Span, ()>, Vec<Error>> {
    RecExpr::try_build(|ctx| {
        let mut pctx = ParseContext::new(input, source, ctx.child());
        let expr = match expression.eof().parse(&mut pctx) {
            Output::Ok(expr) => expr,
            Output::Recovered(_, errs) => {
                return Err(errs);
            }
            Output::Err(err) => {
                return Err(vec![err]);
            }
            Output::Fatal(errs) => {
                return Err(errs);
            }
        };
        let ParseContext { store, .. } = pctx;
        ctx.merge(RecExpr::reduce(store));
        Ok((expr.item, expr.span))
    })
}

fn application(ctx: &mut ParseContext) -> Output<Spanned<Expression>> {
    select! {
        Token::Identifier(id) => Output::Ok(Expression::Variable(id.clone())),
    }
    .spanned()
    .not_followed_by_whitespace()
    .and(expression.surrounded_by(Token::LParen, Token::RParen))
    .map_ctx(|ctx, (func, arg)| Expression::Application {
        function: ctx.insert(func),
        argument: ctx.insert(arg),
    })
    .spanned()
    .parse(ctx)
}

fn atom(ctx: &mut ParseContext) -> Output<Spanned<Expression>> {
    application
        .or(select! {
            "atom":
            Token::Float(f) => Output::Ok(Expression::Float(f)),
            Token::Integer(i) => Output::Ok(Expression::Float(OrderedFloat(i as f64))),
            Token::Identifier(id) => Output::Ok(Expression::Variable(id.clone())),
        }
        .expected(Expected::Float)
        .expected(Expected::Integer)
        .expected(Expected::Identifier)
        .spanned())
        .or(expression.surrounded_by(Token::LParen, Token::RParen))
        .parse(ctx)
}

fn space_multiply(ctx: &mut ParseContext) -> Output<Binary<Spanned<Expression>>> {
    if atom.backtrack_always().parse(ctx).is_ok() {
        Output::Ok(Binary {
            merge: |ctx: &mut ParseContext,
                    left: Spanned<Expression>,
                    span: Span,
                    right: Spanned<Expression>| {
                Spanned {
                    span: &left.span + span + &right.span,
                    item: Expression::Multiply {
                        left: ctx.insert(left),
                        right: ctx.insert(right),
                    },
                }
            },
            precedence: 3,
            associativity: Associativity::Left,
        })
    } else {
        Output::Err(Error::Misc {
            span: ctx.span(),
            message: String::from("Space multiply expected a atom"),
        })
    }
}

fn expression(ctx: &mut ParseContext) -> Output<Spanned<Expression>> {
    atom.pratt(
        select! {
            "prefix":
            Token::Minus => Output::Ok(Prefix {
                merge: |ctx: &mut ParseContext, span: Span, expr: Spanned<Expression>| {
                    Spanned {
                        span: span + &expr.span,
                        item: Expression::Neg(ctx.insert(expr))
                    }
                },
                precedence: 3,
            })
        },
        select! {
            "binary":
            Token::Plus => Output::Ok(Binary {
                merge: |ctx: &mut ParseContext, left: Spanned<Expression>, span: Span, right: Spanned<Expression>| {
                    Spanned {
                        span: &left.span + span + &right.span,
                        item: Expression::Add {
                            left: ctx.insert(left),
                            right: ctx.insert(right),
                        },
                    }
                },
                precedence: 1,
                associativity: Associativity::Left,
            }),
            Token::Minus => Output::Ok(Binary {
                merge: |ctx: &mut ParseContext, left: Spanned<Expression>, span: Span, right: Spanned<Expression>| {
                    Spanned {
                        span: &left.span + span + &right.span,
                        item: Expression::Subtract {
                            minuend: ctx.insert(left),
                            subtrahend: ctx.insert(right),
                        },
                    }
                },
                precedence: 1,
                associativity: Associativity::Left,
            }),
            Token::Asterisk => Output::Ok(Binary {
                merge: |ctx: &mut ParseContext, left: Spanned<Expression>, span: Span, right: Spanned<Expression>| {
                    Spanned {
                        span: &left.span + span + &right.span,
                        item: Expression::Multiply {
                            left: ctx.insert(left),
                            right: ctx.insert(right),
                        },
                    }
                },
                precedence: 2,
                associativity: Associativity::Left,
            }),
            Token::Slash => Output::Ok(Binary {
                merge: |ctx: &mut ParseContext, left: Spanned<Expression>, span: Span, right: Spanned<Expression>| {
                    Spanned {
                        span: &left.span + span + &right.span,
                        item: Expression::Divide {
                            numerator: ctx.insert(left),
                            denominator: ctx.insert(right),
                        },
                    }
                },
                precedence: 2,
                associativity: Associativity::Left,
            }),
            Token::Caret => Output::Ok(Binary {
                merge: |ctx: &mut ParseContext, left: Spanned<Expression>, span: Span, right: Spanned<Expression>| {
                    Spanned {
                        span: &left.span + span + &right.span,
                        item: Expression::Power  {
                            base: ctx.insert(left),
                            exponent: ctx.insert(right),
                        },
                    }
                },
                precedence: 4,
                associativity: Associativity::Right,
            })
        }.or(space_multiply),
        never(),
    )
    .parse(ctx)
}
