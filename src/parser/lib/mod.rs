use crate::ctx::{Class, Insert, StackedStore, Store};
use crate::{
    Expression,
    ctx::StackedRecExpr,
    error::{Error, Expected, Found, Span},
    parser::lib::lexer::Token,
};
use core::ops::ControlFlow;
use iter_tools::Itertools;
use logos::Lexer;
use std::convert::Infallible;
use std::fmt::Debug;
use std::marker::PhantomData;
use std::ops::{Deref, DerefMut, FromResidual, Try};
use tap::Pipe;

pub mod lexer;

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd)]
pub struct Spanned<T> {
    pub span: Span,
    pub item: T,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Output<T> {
    Ok(T),
    Recovered(Option<T>, Vec<Error>),
    Err(Error),
    Fatal(Vec<Error>),
}

/// replace stack with an inline linked list?
pub struct ParseContext<'a, 'b> {
    lexer: Lexer<'a, Token>,
    pub source: &'static str,
    pub store: StackedRecExpr<'b, Expression, Span, ()>,
    pub stack: Option<&'b Stack<'b>>,
}

pub struct Stack<'b> {
    pub parent: Option<&'b Stack<'b>>,
    pub level: Level,
}

#[derive(Debug, PartialEq, Clone)]
pub struct Level {
    open: Token,
    opened_at: Span,
    close: Token,
}

impl<'b> Insert<Expression> for ParseContext<'_, 'b> {
    fn insert(&mut self, value: Spanned<Expression>) -> Class {
        self.store.insert(value.item, value.span)
    }
}

impl<'a, 'b> Deref for ParseContext<'a, 'b> {
    type Target = StackedRecExpr<'b, Expression, Span, ()>;
    fn deref(&self) -> &Self::Target {
        &self.store
    }
}

impl<'a, 'b> DerefMut for ParseContext<'a, 'b> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.store
    }
}

impl<'a, 'b> ParseContext<'a, 'b> {
    pub fn new(
        input: &'a str,
        source: &'static str,
        store: StackedRecExpr<'b, Expression, Span, ()>,
    ) -> Self {
        Self {
            lexer: lexer::lexer(input, source),
            source,
            store,
            stack: None,
        }
    }

    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> Option<Result<Token, Error>> {
        self.lexer.next()
    }

    pub fn span(&self) -> Span {
        Span::new(self.source, self.lexer.span())
    }

    pub fn peek(&self) -> Option<Result<(Token, Span), Error>> {
        let mut lexer = self.lexer.clone();
        match lexer.next() {
            Some(Ok(token)) => Some(Ok((token, Span::new(self.source, lexer.span())))),
            Some(Err(e)) => Some(Err(e)),
            None => None,
        }
    }

    pub fn child<P>(&mut self, parser: &P) -> Output<P::Output>
    where
        P: Parser<'a>,
    {
        let mut child = ParseContext {
            lexer: self.lexer.clone(),
            source: self.source,
            store: self.store.child(),
            stack: self.stack,
        };
        match parser.parse(&mut child) {
            Output::Ok(v) => {
                let ParseContext {
                    lexer,
                    store,
                    source: _,
                    stack: _,
                } = child;
                self.lexer = lexer;
                let reduced = StackedRecExpr::reduce(store);
                self.store.merge(reduced);
                Output::Ok(v)
            }
            Output::Recovered(v, errs) => {
                let ParseContext {
                    lexer,
                    store,
                    source: _,
                    stack: _,
                } = child;
                self.lexer = lexer;
                let reduced = StackedRecExpr::reduce(store);
                self.store.merge(reduced);
                Output::Recovered(v, errs)
            }
            Output::Err(e) => Output::Err(e),
            Output::Fatal(es) => Output::Fatal(es),
        }
    }

    pub fn backtrack<P>(&mut self, parser: &P) -> Output<P::Output>
    where
        P: Parser<'a>,
    {
        let mut child = ParseContext {
            lexer: self.lexer.clone(),
            source: self.source,
            store: self.store.child(),
            stack: self.stack,
        };
        match parser.parse(&mut child) {
            Output::Ok(v) => Output::Ok(v),
            Output::Recovered(v, errs) => Output::Recovered(v, errs),
            Output::Err(e) => Output::Err(e),
            Output::Fatal(es) => Output::Fatal(es),
        }
    }

    pub fn info(&self, target: &str) {
        let lexer = self.lexer.clone();
        let tokens = lexer.take(5).collect_vec();
        log::info!(target: target, "Next tokens: {:?}", tokens);
    }
}

pub trait Parser<'a>: Sized {
    type Output;

    fn combine<B, O>(
        self,
        other: B,
        res: impl Fn(Output<(Self::Output, B::Output)>) -> Output<O>,
    ) -> impl Parser<'a, Output = O>
    where
        B: Parser<'a>,
    {
        move |ctx: &mut ParseContext<'a, '_>| {
            self.parse(ctx)
                .map(|left| other.parse(ctx).map(|right| (left, right)))
                .flatten()
                .pipe(&res)
        }
    }

    fn parse<'b, 'c>(&self, ctx: &'c mut ParseContext<'a, 'b>) -> Output<Self::Output>;

    fn surrounded_by(self, open: Token, close: Token) -> impl Parser<'a, Output = Self::Output> {
        just(open).ignore_and(self).and_ignore(just(close))
    }

    fn spanned(self) -> impl Parser<'a, Output = Spanned<Self::Output>> {
        move |ctx: &mut ParseContext<'a, '_>| {
            let mut lexer = ctx.lexer.clone();
            lexer.next();
            let start = lexer.span().start;
            self.parse(ctx).map(|item| {
                let end = ctx.lexer.span().end;
                Spanned {
                    span: Span::new(ctx.source, start..end),
                    item,
                }
            })
        }
    }

    fn expected(self, expected: Expected) -> impl Parser<'a, Output = Self::Output> {
        move |ctx: &mut ParseContext<'a, '_>| {
            let peek = ctx.peek();
            match self.parse(ctx) {
                Output::Ok(v) => Output::Ok(v),
                Output::Recovered(v, errs) => Output::Recovered(v, errs),
                Output::Fatal(f) => Output::Fatal(f),
                Output::Err(e) => match peek {
                    Some(Ok((found, span))) => Output::Err(
                        e + Error::ExpectedFound {
                            span,
                            expected: expected.clone(),
                            found: Found::Token(found),
                        },
                    ),
                    None => Output::Err(
                        e + Error::ExpectedFound {
                            span: ctx.span(),
                            expected: expected.clone(),
                            found: Found::EOF,
                        },
                    ),
                    _ => Output::Err(e),
                },
            }
        }
    }

    fn pratt(
        self,
        prefix: impl Parser<'a, Output = Prefix<Self::Output>>,
        binary: impl Parser<'a, Output = Binary<Self::Output>>,
        postfix: impl Parser<'a, Output = Postfix<Self::Output>>,
    ) -> impl Parser<'a, Output = Self::Output> {
        Pratt {
            atom: self,
            prefix,
            binary,
            postfix,
            _marker: PhantomData,
        }
    }

    fn map<O>(self, f: impl Fn(Self::Output) -> O) -> impl Parser<'a, Output = O> {
        move |ctx: &mut ParseContext<'a, '_>| self.parse(ctx).map(&f)
    }

    fn map_ctx<O>(
        self,
        f: impl for<'b, 'c> Fn(&'c mut ParseContext<'a, 'b>, Self::Output) -> O,
    ) -> impl Parser<'a, Output = O> {
        move |ctx: &mut ParseContext<'a, '_>| self.parse(ctx).map(|item| f(ctx, item))
    }

    fn info(self, target: &str) -> impl Parser<'a, Output = Self::Output>
    where
        Self::Output: Debug,
    {
        move |ctx: &mut ParseContext<'a, '_>| {
            ctx.info(target);
            let result = self.parse(ctx);
            log::info!(target: target, "Parsed: {:?}", result);
            ctx.info(target);
            result
        }
    }

    fn filter(
        self,
        cond: impl Fn(&Self::Output) -> bool,
    ) -> impl Parser<'a, Output = Self::Output> {
        move |ctx: &mut ParseContext<'a, '_>| {
            let res = self.parse(ctx)?;
            if cond(&res) {
                Output::Ok(res)
            } else {
                Output::Err(Error::Misc {
                    span: ctx.span(),
                    message: "Filter condition not met".to_string(),
                })
            }
        }
    }

    fn or(
        self,
        otherwise: impl Parser<'a, Output = Self::Output>,
    ) -> impl Parser<'a, Output = Self::Output> {
        move |ctx: &mut ParseContext<'a, '_>| {
            let a = ctx.child(&self);
            let b = if !a.is_ok() && !a.is_fatal() {
                Some(otherwise.parse(ctx))
            } else {
                None
            };
            match (a, b) {
                (Output::Ok(v), _) => Output::Ok(v),
                (_, Some(Output::Ok(v))) => Output::Ok(v),
                (Output::Recovered(v, errs), _) => Output::Recovered(v, errs),
                (_, Some(Output::Recovered(v, errs))) => Output::Recovered(v, errs),
                (Output::Err(e1), Some(Output::Err(e2))) => Output::Err(e1 + e2),
                (Output::Fatal(errs), _) => Output::Fatal(errs),
                (_, Some(Output::Fatal(errs))) => Output::Fatal(errs),
                (v, None) => v,
            }
        }
    }

    fn and<P>(self, other: P) -> impl Parser<'a, Output = (Self::Output, P::Output)>
    where
        P: Parser<'a>,
    {
        self.combine(other, |res| res)
    }

    fn and_ignore<P>(self, other: P) -> impl Parser<'a, Output = Self::Output>
    where
        P: Parser<'a>,
    {
        self.combine(other, |res| res.map(|(a, _b)| a))
    }

    fn ignore_and<P>(self, other: P) -> impl Parser<'a, Output = P::Output>
    where
        P: Parser<'a>,
    {
        self.combine(other, |res| res.map(|(_a, b)| b))
    }

    fn and_then<O>(
        self,
        other: impl for<'b, 'c> Fn(&'c mut ParseContext<'a, 'b>, &'c Self::Output) -> Output<O>,
    ) -> impl Parser<'a, Output = (Self::Output, O)> {
        move |ctx: &mut ParseContext<'a, '_>| {
            let a = self.parse(ctx)?;
            let b = other(ctx, &a)?;
            Output::Ok((a, b))
        }
    }

    fn and_then_ignore<O>(
        self,
        other: impl for<'b, 'c> Fn(&'c mut ParseContext<'a, 'b>, &'c Self::Output) -> Output<O>,
    ) -> impl Parser<'a, Output = O> {
        move |ctx: &mut ParseContext<'a, '_>| {
            let a = self.parse(ctx)?;
            let b = other(ctx, &a)?;
            Output::Ok(b)
        }
    }

    fn as_ref<'b>(&'b self) -> impl Parser<'a, Output = Self::Output> + 'b {
        move |ctx: &mut ParseContext<'a, '_>| self.parse(ctx)
    }

    fn backtrack(self) -> impl Parser<'a, Output = Self::Output> {
        move |ctx: &mut ParseContext<'a, '_>| ctx.child(&self)
    }

    fn backtrack_always(self) -> impl Parser<'a, Output = Self::Output> {
        move |ctx: &mut ParseContext<'a, '_>| ctx.backtrack(&self)
    }

    fn tap_ctx(
        self,
        f: impl for<'b, 'c> Fn(&'b mut ParseContext<'a, 'c>),
    ) -> impl Parser<'a, Output = Self::Output> {
        move |ctx: &mut ParseContext<'a, '_>| {
            let result = self.parse(ctx);
            f(ctx);
            result
        }
    }

    fn eof(self) -> impl Parser<'a, Output = Self::Output> {
        self.and(eof).map(|(item, _)| item)
    }

    fn followed_by_whitespace(self) -> impl Parser<'a, Output = Self::Output>
    where
        Self::Output: Debug,
    {
        move |ctx: &mut ParseContext<'a, '_>| {
            let item = self.parse(ctx)?;
            let span = ctx.lexer.span();
            let (next_span, token) = match ctx.peek() {
                Some(Ok((token, span))) => (span, token),
                Some(Err(e)) => return Output::Fatal(vec![e]),
                None => return Output::Ok(item),
            };
            if span.end < next_span.range.start {
                Output::Ok(item)
            } else {
                Output::Err(Error::ExpectedFound {
                    span: next_span,
                    expected: Expected::Whitespace,
                    found: Found::Token(token),
                })
            }
        }
    }

    fn not_followed_by_whitespace(self) -> impl Parser<'a, Output = Self::Output> {
        move |ctx: &mut ParseContext<'a, '_>| {
            let item = self.parse(ctx)?;
            let span = ctx.lexer.span();
            let (next_span, token) = match ctx.peek() {
                Some(Ok((token, span))) => (span, token),
                Some(Err(e)) => return Output::Fatal(vec![e]),
                None => return Output::Ok(item),
            };
            if span.end == next_span.range.start {
                Output::Ok(item)
            } else {
                Output::Err(Error::ExpectedFound {
                    span: next_span,
                    expected: Expected::NoWhitespace,
                    found: Found::Token(token),
                })
            }
        }
    }
}

pub fn eof(ctx: &mut ParseContext) -> Output<()> {
    match ctx.peek() {
        Some(Ok((token, span))) => Output::Err(Error::ExpectedFound {
            span,
            expected: Expected::EOF,
            found: Found::Token(token),
        }),
        Some(Err(e)) => Output::Fatal(vec![e]),
        None => Output::Ok(()),
    }
}

pub fn whitespace(ctx: &mut ParseContext) -> Output<()> {
    let span = ctx.span();
    let (next_span, token) = match ctx.peek() {
        Some(Ok((token, span))) => (span, token),
        Some(Err(e)) => return Output::Fatal(vec![e]),
        None => {
            return Output::Err(Error::ExpectedFound {
                span,
                expected: Expected::Whitespace,
                found: Found::EOF,
            });
        }
    };
    if span.range.end < next_span.range.start {
        Output::Ok(())
    } else {
        Output::Err(Error::ExpectedFound {
            span: next_span,
            expected: Expected::Whitespace,
            found: Found::Token(token),
        })
    }
}

#[derive(Debug)]
pub struct Prefix<I> {
    pub merge: fn(&mut ParseContext, Span, I) -> I,
    pub precedence: u8,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Associativity {
    Left,
    Right,
}

#[derive(Debug)]
pub struct Binary<I> {
    pub merge: fn(&mut ParseContext, I, Span, I) -> I,
    pub precedence: u8,
    pub associativity: Associativity,
}

#[derive(Debug)]
pub struct Postfix<I> {
    pub merge: fn(&mut ParseContext, I, Span) -> I,
    pub precedence: u8,
}

pub struct Pratt<'a, Atom, Pre, Bin, Post>
where
    Atom: Parser<'a>,
    Pre: Parser<'a, Output = Prefix<Atom::Output>>,
    Bin: Parser<'a, Output = Binary<Atom::Output>>,
    Post: Parser<'a, Output = Postfix<Atom::Output>>,
{
    atom: Atom,
    prefix: Pre,
    binary: Bin,
    postfix: Post,
    _marker: PhantomData<&'a ()>,
}

impl<'a, Atom, Pre, Bin, Post> Pratt<'a, Atom, Pre, Bin, Post>
where
    Atom: Parser<'a>,
    Pre: Parser<'a, Output = Prefix<Atom::Output>>,
    Bin: Parser<'a, Output = Binary<Atom::Output>>,
    Post: Parser<'a, Output = Postfix<Atom::Output>>,
{
    fn pratt<'b, 'c>(
        &self,
        ctx: &'c mut ParseContext<'a, 'b>,
        min_precedence: u8,
    ) -> Output<Atom::Output> {
        let mut state = self
            .prefix
            .as_ref()
            .filter(|prefix| prefix.precedence > min_precedence)
            .spanned()
            .and_then(|ctx, Spanned { item: prefix, .. }| self.pratt(ctx, prefix.precedence))
            .map_ctx(|ctx, (Spanned { item: prefix, span }, expr)| (prefix.merge)(ctx, span, expr))
            .or(self.atom.as_ref())
            .parse(ctx)?;
        while let Some(Spanned { item: bin, span }) = self
            .binary
            .as_ref()
            .filter(|bin| bin.precedence >= min_precedence)
            .spanned()
            .backtrack()
            .parse(ctx)
            .drop_error()
            .recovered_to_fatal()?
        {
            let next_min_precedence = match bin.associativity {
                Associativity::Left => bin.precedence + 1,
                Associativity::Right => bin.precedence,
            };
            let right = self.pratt(ctx, next_min_precedence)?;
            state = (bin.merge)(ctx, state, span, right);
        }
        while let Some(Spanned { item: post, span }) = self
            .postfix
            .as_ref()
            .filter(|post| post.precedence > min_precedence)
            .spanned()
            .backtrack()
            .parse(ctx)
            .drop_error()
            .recovered_to_fatal()?
        {
            state = (post.merge)(ctx, state, span);
        }
        Output::Ok(state)
    }
}

impl<'a, Atom, Pre, Bin, Post> Parser<'a> for Pratt<'a, Atom, Pre, Bin, Post>
where
    Atom: Parser<'a>,
    Pre: Parser<'a, Output = Prefix<Atom::Output>>,
    Bin: Parser<'a, Output = Binary<Atom::Output>>,
    Post: Parser<'a, Output = Postfix<Atom::Output>>,
{
    type Output = Atom::Output;

    fn parse<'b, 'c>(&self, ctx: &'c mut ParseContext<'a, 'b>) -> Output<Self::Output> {
        self.pratt(ctx, 0)
    }
}

pub fn just<'a>(s: Token) -> impl Parser<'a, Output = Token> {
    move |ctx: &mut ParseContext| {
        let next = ctx.next();
        match next {
            Some(Err(e)) => Output::Fatal(vec![e]),
            Some(Ok(t)) if t == s => Output::Ok(t),
            Some(Ok(t)) => Output::Err(Error::ExpectedFound {
                span: ctx.span(),
                expected: Expected::Token(s.clone()),
                found: Found::Token(t),
            }),
            None => Output::Err(Error::ExpectedFound {
                span: ctx.span(),
                expected: Expected::Token(s.clone()),
                found: Found::EOF,
            }),
        }
    }
}

pub trait ToPrefixOperator<'a> {
    type Output;
    fn prefix(self, precedence: u8) -> impl Parser<'a, Output = Prefix<Self::Output>>;
}

impl<'a, I, T> ToPrefixOperator<'a> for T
where
    T: Parser<'a, Output = fn(&mut ParseContext, Span, I) -> I>,
{
    type Output = I;
    fn prefix(self, precedence: u8) -> impl Parser<'a, Output = Prefix<Self::Output>> {
        self.map(move |op| Prefix {
            merge: op,
            precedence,
        })
    }
}

pub trait ToBinaryOperator<'a> {
    type Output;
    fn binary(
        self,
        precedence: u8,
        associativity: Associativity,
    ) -> impl Parser<'a, Output = Binary<Self::Output>>;
}

impl<'a, I, T> ToBinaryOperator<'a> for T
where
    T: Parser<'a, Output = fn(&mut ParseContext, I, Span, I) -> I>,
{
    type Output = I;
    fn binary(
        self,
        precedence: u8,
        associativity: Associativity,
    ) -> impl Parser<'a, Output = Binary<Self::Output>> {
        self.map(move |op| Binary {
            merge: op,
            precedence,
            associativity,
        })
    }
}

pub trait ToPostfixOperator<'a> {
    type Output;
    fn postfix(self, precedence: u8) -> impl Parser<'a, Output = Postfix<Self::Output>>;
}

impl<'a, I, T> ToPostfixOperator<'a> for T
where
    T: Parser<'a, Output = fn(&mut ParseContext, I, Span) -> I>,
{
    type Output = I;
    fn postfix(self, precedence: u8) -> impl Parser<'a, Output = Postfix<Self::Output>> {
        self.map(move |op| Postfix {
            merge: op,
            precedence,
        })
    }
}

#[macro_export]
macro_rules! select {
    (@expr($name:expr, $outer:ident, { $( ($( $arm:tt )*) )* }) $pat:pat $(if $if:expr)? => |$ctx:ident| $expr:expr, $($tt:tt)+) => {
        select!(@expr(
            $name,
            $outer,
            {
                $( ($( $arm )*) )*
                (
                    Some(Ok($pat)) $(if $if)? => {
                        #[allow(unused_mut)]
                        let mut $ctx = $outer;
                        $expr
                    }
                )
            }
        ) $($tt)*)
    };
    (@expr($name:expr, $outer:ident, { $( ($( $arm:tt )*) )* }) $pat:pat $(if $if:expr)? => $expr:expr, $($tt:tt)+) => {
        select!(@expr(
            $name,
            $outer,
            {
                $( ($( $arm )*) )*
                (
                    Some(Ok($pat)) $(if $if)? => {
                        $expr
                    }
                )
            }
        ) $($tt)*)
    };
    (@expr($name:expr, $outer:ident, { $( ($( $arm:tt )*) )* }) $pat:pat $(if $if:expr)? => |$ctx:ident| $expr:expr $(,)?) => {
        select!(@end(
            $name,
            $outer,
            {
                $( ($( $arm )*) )*
                (
                    Some(Ok($pat)) $(if $if)? => {
                        #[allow(unused_mut)]
                        let mut $ctx = $outer;
                        $expr
                    }
                )
            }
        ))
    };
    (@expr($name:expr, $outer:ident, { $( ($( $arm:tt )*) )* }) $pat:pat $(if $if:expr)? => $expr:expr $(,)?) => {
        select!(@end(
            $name,
            $outer,
            {
                $( ($( $arm )*) )*
                (
                    Some(Ok($pat)) $(if $if)? => {
                        $expr
                    }
                )
            }
        ))
    };
    (@end($name:expr, $outer:ident, { $( ($( $arm:tt )*) )* })) => {
        match $outer.next() {
            Some(Err(e)) => Output::Fatal(vec![e]),
            $($($arm)*,)*
            _ => Output::Err(Error::Misc {
                span: $outer.span(),
                message: format!("No matching pattern in select! {}", $name),
            }),
        }
    };
    (@expr($($tt:tt)*) $($outer:tt)*) => {
        compile_error!(stringify!(@expr($($tt)*) $($outer)*))
    };
    ($name:literal : $($tt:tt)*) => {
        (move |ctx: &mut ParseContext<'_, '_>| {
          select!(@expr($name, ctx, {}) $($tt)*)
        })
    };
    ($($tt:tt)*) => {
        (move |ctx: &mut ParseContext<'_, '_>| {
          select!(@expr("", ctx, {}) $($tt)*)
        })
    };
}

impl<'a, P, O> Parser<'a> for P
where
    P: Fn(&mut ParseContext<'a, '_>) -> Output<O>,
{
    type Output = O;

    fn parse<'b, 'c>(&self, ctx: &'c mut ParseContext<'a, 'b>) -> Output<Self::Output> {
        self(ctx)
    }
}

impl<T> Try for Output<T> {
    type Output = T;
    type Residual = Output<Infallible>;

    fn from_output(output: T) -> Self {
        Output::Ok(output)
    }

    fn branch(self) -> ControlFlow<Self::Residual, Self::Output> {
        match self {
            Output::Ok(v) => ControlFlow::Continue(v),
            Output::Recovered(_, errs) => ControlFlow::Break(Output::Recovered(None, errs)),
            Output::Err(e) => ControlFlow::Break(Output::Err(e)),
            Output::Fatal(es) => ControlFlow::Break(Output::Fatal(es)),
        }
    }
}

impl<T> FromResidual<Output<Infallible>> for Output<T> {
    fn from_residual(residual: Output<Infallible>) -> Self {
        match residual {
            Output::Err(e) => Output::Err(e),
            Output::Fatal(es) => Output::Fatal(es),
            Output::Recovered(_, errs) => Output::Recovered(None, errs),
        }
    }
}

impl<T> Output<T> {
    pub fn is_ok(&self) -> bool {
        matches!(self, Output::Ok(_))
    }

    pub fn is_recovered(&self) -> bool {
        matches!(self, Output::Recovered(_, _))
    }

    pub fn is_err(&self) -> bool {
        matches!(self, Output::Err(_))
    }

    pub fn is_fatal(&self) -> bool {
        matches!(self, Output::Fatal(_))
    }

    pub fn map<U>(self, f: impl FnOnce(T) -> U) -> Output<U> {
        match self {
            Output::Ok(v) => Output::Ok(f(v)),
            Output::Recovered(Some(v), errs) => Output::Recovered(Some(f(v)), errs),
            Output::Recovered(None, errs) => Output::Recovered(None, errs),
            Output::Err(e) => Output::Err(e),
            Output::Fatal(es) => Output::Fatal(es),
        }
    }

    pub fn or_else(self, f: impl FnOnce() -> Output<T>) -> Self {
        match self {
            Output::Ok(v) => Output::Ok(v),
            Output::Recovered(v, errs) => Output::Recovered(v, errs),
            Output::Err(_) => f(),
            Output::Fatal(errs) => Output::Fatal(errs),
        }
    }

    pub fn drop_error(self) -> Output<Option<T>> {
        match self {
            Output::Ok(v) => Output::Ok(Some(v)),
            Output::Recovered(v, errs) => Output::Recovered(Some(v), errs),
            Output::Err(_) => Output::Ok(None),
            Output::Fatal(errs) => Output::Fatal(errs),
        }
    }

    pub fn recovered_to_fatal(self) -> Self {
        match self {
            Output::Recovered(_, errs) => Output::Fatal(errs),
            x => x,
        }
    }
}

impl<T> Output<Output<T>> {
    fn flatten(self) -> Output<T> {
        match self {
            Output::Ok(inner) => inner,
            Output::Recovered(Some(Output::Ok(v)), errs) => Output::Recovered(Some(v), errs),
            Output::Recovered(Some(Output::Recovered(v, mut inner_errs)), mut outer_errs) => {
                outer_errs.append(&mut inner_errs);
                Output::Recovered(v, outer_errs)
            }
            Output::Recovered(Some(Output::Err(e)), mut errs) => {
                errs.push(e);
                Output::Fatal(errs)
            }
            Output::Recovered(Some(Output::Fatal(mut es)), mut outer_errs) => {
                outer_errs.append(&mut es);
                Output::Fatal(outer_errs)
            }
            Output::Recovered(None, errs) => Output::Recovered(None, errs),
            Output::Err(e) => Output::Err(e),
            Output::Fatal(es) => Output::Fatal(es),
        }
    }
}

pub fn never<'a, O>() -> impl Parser<'a, Output = O> {
    move |ctx: &mut ParseContext<'a, '_>| Output::<O>::Err(Error::Shrug(ctx.span()))
}

pub fn none<'a>() -> impl Parser<'a, Output = ()> {
    move |_: &mut ParseContext<'a, '_>| Output::Ok(())
}
