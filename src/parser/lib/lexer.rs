use std::{
    fmt::{self, Display, Formatter},
    sync::Arc,
};

use logos::{Lexer, Logos};
use ordered_float::OrderedFloat;

use crate::error::{Error, Span};

#[derive(Debug, Clone, PartialEq, Eq, Logos)]
#[logos(skip r"[ \t\n\f]+")]
#[logos(extras = &'static str)]
#[logos(error(
    Error,
    callback = |lex| Error::UnknownCharacter {
        span: Span::new(lex.extras, lex.span()),
        character: lex.slice().chars().next().unwrap()
    }
))]
#[rustfmt::skip]
pub enum Token {
    // Keywords
    #[token("let")] Let, #[token("def")] Def, #[token("in")] In,
    #[token("if")] If, #[token("then")] Then, #[token("else")] Else,
    #[token("fn")] Fn, #[token("return")] Return, #[token("match")] Match,
    #[token("with")] With, #[token("type")] Type, #[token("struct")] Struct,
    #[token("enum")] Enum, #[token("pub")] Pub, #[token("use")] Use,
    #[token("mod")] Mod,

    // Symbols
    #[token("=")] Equal, #[token("->")] Arrow, #[token("=>")] FatArrow,
    #[token("(")] LParen, #[token(")")] RParen, #[token("{")] LBrace,
    #[token("}")] RBrace, #[token("[") ] LBracket, #[token("]")] RBracket,
    #[token(",")] Comma, #[token(";")] Semicolon, #[token(":")] Colon,
    #[token("::")] DoubleColon, #[token(".")] Dot, #[token("..")] DoubleDot,
    #[token("+")] Plus, #[token("-")] Minus, #[token("*")] Asterisk,
    #[token("/")] Slash, #[token("%")] Percent, #[token("!")] Bang,
    #[token("<")] LessThan, #[token(">")] GreaterThan,
    #[token("<=")] LessEqual, #[token(">=")] GreaterEqual,
    #[token("==")] EqualEqual, #[token("!=")] NotEqual,
    #[token("&&")] AndAnd, #[token("||")] OrOr,
    #[token("&")] Anpersand, #[token("|")] Pipe, #[token("^")] Caret,
    #[token("#")] Hash, #[token("@")] At, #[token("~")] Tilde,
    #[token("|>")] PipeOperator, #[token("$")] Dollar,
    #[token("_", priority = 8)] Underscore, #[token("?")] QuestionMark,

    #[regex(r"(\p{L}\p{M}*)*", identifier)]
    Identifier(Arc<str>),
    #[regex(r"[0-9]+", integer, priority = 3)]
    Integer(i64),
    #[regex(r"[0-9]+(\.[0-9]+)?([eE][+-]?[0-9.]+)?", float)]
    Float(OrderedFloat<f64>),
}

fn identifier(lex: &mut Lexer<Token>) -> Arc<str> {
    Arc::from(lex.slice())
}

fn integer(lex: &mut Lexer<Token>) -> i64 {
    lex.slice().parse::<i64>().expect("Failed to parse integer")
}

fn float(lex: &mut Lexer<Token>) -> Result<OrderedFloat<f64>, Error> {
    lex.slice()
        .parse::<f64>()
        .map(OrderedFloat)
        .map_err(|_| Error::InvalidFloat {
            span: Span::new(lex.extras, lex.span()),
            literal: lex.slice().to_string(),
        })
}

pub fn lexer<'a>(input: &'a str, source: &'static str) -> Lexer<'a, Token> {
    Token::lexer_with_extras(input, source)
}

pub fn lex(input: &str, source: &'static str) -> Result<Vec<Token>, Error> {
    lexer(input, source).try_collect()
}

impl Display for Token {
    fn fmt(&self, fmt: &mut Formatter) -> fmt::Result {
        match self {
            Token::Let => write!(fmt, "let"),
            Token::Def => write!(fmt, "def"),
            Token::In => write!(fmt, "in"),
            Token::If => write!(fmt, "if"),
            Token::Then => write!(fmt, "then"),
            Token::Else => write!(fmt, "else"),
            Token::Fn => write!(fmt, "fn"),
            Token::Return => write!(fmt, "return"),
            Token::Match => write!(fmt, "match"),
            Token::With => write!(fmt, "with"),
            Token::Type => write!(fmt, "type"),
            Token::Struct => write!(fmt, "struct"),
            Token::Enum => write!(fmt, "enum"),
            Token::Pub => write!(fmt, "pub"),
            Token::Use => write!(fmt, "use"),
            Token::Mod => write!(fmt, "mod"),
            Token::Equal => write!(fmt, "="),
            Token::Arrow => write!(fmt, "->"),
            Token::FatArrow => write!(fmt, "=>"),
            Token::LParen => write!(fmt, "("),
            Token::RParen => write!(fmt, ")"),
            Token::LBrace => write!(fmt, "{{"),
            Token::RBrace => write!(fmt, "}}"),
            Token::LBracket => write!(fmt, "["),
            Token::RBracket => write!(fmt, "]"),
            Token::Comma => write!(fmt, ","),
            Token::Semicolon => write!(fmt, ";"),
            Token::Colon => write!(fmt, ":"),
            Token::DoubleColon => write!(fmt, "::"),
            Token::Dot => write!(fmt, "."),
            Token::DoubleDot => write!(fmt, ".."),
            Token::Plus => write!(fmt, "+"),
            Token::Minus => write!(fmt, "-"),
            Token::Asterisk => write!(fmt, "*"),
            Token::Percent => write!(fmt, "%"),
            Token::Slash => write!(fmt, "/"),
            Token::Bang => write!(fmt, "!"),
            Token::LessThan => write!(fmt, "<"),
            Token::GreaterThan => write!(fmt, ">"),
            Token::LessEqual => write!(fmt, "<="),
            Token::GreaterEqual => write!(fmt, ">="),
            Token::EqualEqual => write!(fmt, "=="),
            Token::NotEqual => write!(fmt, "!="),
            Token::AndAnd => write!(fmt, "&&"),
            Token::OrOr => write!(fmt, "||"),
            Token::Anpersand => write!(fmt, "&"),
            Token::Pipe => write!(fmt, "|"),
            Token::Caret => write!(fmt, "^"),
            Token::Hash => write!(fmt, "#"),
            Token::At => write!(fmt, "@"),
            Token::Tilde => write!(fmt, "~"),
            Token::PipeOperator => write!(fmt, "|>"),
            Token::Dollar => write!(fmt, "$"),
            Token::Underscore => write!(fmt, "_"),
            Token::Identifier(s) => write!(fmt, "{}", s),
            Token::Integer(s) => write!(fmt, "{}", s),
            Token::Float(s) => write!(fmt, "{}", s),
            Token::QuestionMark => write!(fmt, "?"),
        }
    }
}
