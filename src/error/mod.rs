use ariadne::{Label, Report, ReportBuilder, ReportKind};
use derive_more::Display;
use enum_assoc::Assoc;
use std::{
    cmp::Ordering,
    fmt::Display,
    marker::Tuple,
    ops::{Add, Range},
};
use tap::Pipe;
use yansi::{Color, Paint};

use crate::parser::lib::lexer::Token;

pub const CORRECT: Color = Color::Green;
pub const ERROR: Color = Color::Red;
pub const WARNING: Color = Color::Yellow;
pub const NOTE: Color = Color::BrightCyan;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Display)]
#[display("{}:{}..{}", source, range.start, range.end)]
pub struct Span {
    pub source: &'static str,
    pub range: Range<usize>,
}

#[derive(Debug, Clone, PartialEq, Display, Assoc)]
#[func(fn note(&self) -> Option<String>)]
#[func(fn span(&self) -> Span)]
#[func(fn code(&self) -> u32)]
#[func(fn label(&self) -> Option<String>)]
#[func(fn specificity(&self) -> u8)]
pub enum Error {
    #[display("{}", rainbow("¯\\_(ツ)_/¯"))]
    #[assoc(code = 1000)]
    #[assoc(note = "An unknown error occurred.".paint(NOTE).to_string())]
    #[assoc(span = _0.clone())]
    #[assoc(label = self.to_string())]
    #[assoc(specificity = 0)]
    Shrug(Span),

    #[display("Unknown character '{}'", character.paint(ERROR))]
    #[assoc(code = 1001)]
    #[assoc(span = _span.clone())]
    #[assoc(label = self.to_string())]
    #[assoc(specificity = 2)]
    UnknownCharacter { span: Span, character: char },

    #[display("Expected {} found {}", expected.to_string().paint(CORRECT), found.to_string().paint(ERROR))]
    #[assoc(code = 1002)]
    #[assoc(span = _span.clone())]
    #[assoc(label = self.to_string())]
    #[assoc(specificity = 2)]
    ExpectedFound {
        span: Span,
        expected: Expected,
        found: Found,
    },

    #[display("Invalid float literal '{}'", literal.paint(ERROR))]
    #[assoc(code = 1003)]
    #[assoc(note = "Float literals must be in the format '{number}.{remainder}e{exponent}'.".paint(NOTE).to_string())]
    #[assoc(span = _span.clone())]
    #[assoc(label = self.to_string())]
    #[assoc(specificity = 2)]
    InvalidFloat { span: Span, literal: String },

    #[display("{}", message.paint(ERROR))]
    #[assoc(code = 1004)]
    #[assoc(span = _span.clone())]
    #[assoc(label = self.to_string())]
    #[assoc(specificity = 1)]
    Misc { span: Span, message: String },
}

#[derive(Debug, Clone, PartialEq)]
pub enum Expected {
    OneOf(Vec<Expected>),
    Token(Token),
    Whitespace,
    NoWhitespace,
    Float,
    Integer,
    Identifier,
    EOF,
}

impl Add for Expected {
    type Output = Expected;

    fn add(self, rhs: Self) -> Self::Output {
        match (self, rhs) {
            (Expected::OneOf(mut options), Expected::OneOf(mut options2)) => {
                options.append(&mut options2);
                Expected::OneOf(options)
            }
            (Expected::OneOf(mut options), other) => {
                options.push(other);
                Expected::OneOf(options)
            }
            (other, Expected::OneOf(mut options)) => {
                options.push(other);
                Expected::OneOf(options)
            }
            (a, b) => Expected::OneOf(vec![a, b]),
        }
    }
}

impl Display for Expected {
    fn fmt(&self, fmt: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Expected::Token(token) => write!(fmt, "'{}'", token),
            Expected::Whitespace => write!(fmt, "whitespace"),
            Expected::NoWhitespace => write!(fmt, "no whitespace"),
            Expected::EOF => write!(fmt, "end of file"),
            Expected::OneOf(options) => {
                let options: Vec<String> = options.iter().map(|e| e.to_string()).collect();
                write!(fmt, "one of {}", options.join(", "))
            }
            Expected::Float => write!(fmt, "float"),
            Expected::Integer => write!(fmt, "integer"),
            Expected::Identifier => write!(fmt, "identifier"),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Found {
    Token(Token),
    Whitespace,
    EOF,
}

impl Display for Found {
    fn fmt(&self, fmt: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Found::Token(token) => write!(fmt, "'{}'", token),
            Found::Whitespace => write!(fmt, "whitespace"),
            Found::EOF => write!(fmt, "end of file"),
        }
    }
}

pub fn rainbow(str: &str) -> String {
    let colors = ["red", "yellow", "green", "cyan", "blue", "magenta"];
    str.chars()
        .enumerate()
        .map(|(i, c)| {
            let color = colors[i % colors.len()];
            match color {
                "red" => c.to_string().red().to_string(),
                "yellow" => c.to_string().yellow().to_string(),
                "green" => c.to_string().green().to_string(),
                "cyan" => c.to_string().cyan().to_string(),
                "blue" => c.to_string().blue().to_string(),
                "magenta" => c.to_string().magenta().to_string(),
                _ => c.to_string(),
            }
        })
        .collect()
}

impl PartialOrd for Error {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        if self.span().source != other.span().source {
            return None;
        }
        match self.specificity().cmp(&other.specificity()) {
            std::cmp::Ordering::Less => return Some(std::cmp::Ordering::Less),
            std::cmp::Ordering::Greater => return Some(std::cmp::Ordering::Greater),
            std::cmp::Ordering::Equal => {}
        }
        self.span().range.end.partial_cmp(&other.span().range.end)
    }
}

impl Span {
    pub fn new(source: &'static str, range: Range<usize>) -> Self {
        Self { source, range }
    }
}

impl PartialOrd for Span {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        if self.source != other.source {
            return None;
        }
        self.range.start.partial_cmp(&other.range.start)
    }
}

impl Default for Error {
    fn default() -> Self {
        Self::Shrug(Span {
            source: "<unknown>",
            range: 0..0,
        })
    }
}

impl Error {
    pub fn report(&self) -> Report<'_, Span> {
        self.build().finish()
    }

    pub fn build(&self) -> ReportBuilder<'static, Span> {
        Report::build(ReportKind::Error, self.span())
            .with_code(self.code())
            .with_message(self.to_string())
            .pipe(|r| {
                if let Some(note) = self.note() {
                    r.with_note(note)
                } else {
                    r
                }
            })
            .pipe(|r| {
                if let Some(label) = self.label() {
                    r.with_label(
                        Label::new(self.span())
                            .with_message(label)
                            .with_color(ERROR),
                    )
                } else {
                    r
                }
            })
    }
}

impl Add for Error {
    type Output = Error;

    fn add(self, rhs: Self) -> Self::Output {
        let ordering = self.partial_cmp(&rhs);
        match (self, rhs, ordering) {
            (
                Self::ExpectedFound {
                    span,
                    expected,
                    found,
                },
                Self::ExpectedFound {
                    expected: expected2,
                    found: found2,
                    ..
                },
                Some(Ordering::Equal)
            ) if found == found2 => {
                Self::ExpectedFound {
                    span,
                    expected: expected + expected2,
                    found,
                }
            }
            (a, _, Some(Ordering::Greater)) => a,
            (a, _, Some(Ordering::Equal)) => a,
            (a, _, None) => a,
            (_, b, _) /* if b < a */ => b,
        }
    }
}

impl Add for Span {
    type Output = Span;

    fn add(self, rhs: Self) -> Self::Output {
        if self.source != rhs.source {
            panic!("Cannot add spans from different sources");
        }
        Span {
            source: self.source,
            range: self.range.start.min(rhs.range.start)..self.range.end.max(rhs.range.end),
        }
    }
}

impl<'a> Add<&'a Span> for Span {
    type Output = Span;

    fn add(self, rhs: &'a Span) -> Self::Output {
        if self.source != rhs.source {
            panic!("Cannot add spans from different sources");
        }
        Span {
            source: self.source,
            range: self.range.start.min(rhs.range.start)..self.range.end.max(rhs.range.end),
        }
    }
}

impl Add<Span> for &Span {
    type Output = Span;

    fn add(self, rhs: Span) -> Self::Output {
        if self.source != rhs.source {
            panic!("Cannot add spans from different sources");
        }
        Span {
            source: self.source,
            range: self.range.start.min(rhs.range.start)..self.range.end.max(rhs.range.end),
        }
    }
}

impl<'b> Add<&'b Span> for &'b Span {
    type Output = Span;

    fn add(self, rhs: &'b Span) -> Self::Output {
        if self.source != rhs.source {
            panic!("Cannot add spans from different sources");
        }
        Span {
            source: self.source,
            range: self.range.start.min(rhs.range.start)..self.range.end.max(rhs.range.end),
        }
    }
}

impl ariadne::Span for Span {
    type SourceId = &'static str;
    fn source(&self) -> &Self::SourceId {
        &self.source
    }
    fn start(&self) -> usize {
        self.range.start
    }
    fn end(&self) -> usize {
        self.range.end
    }
}

/*
 * Context.resource::<Time>() -> Resource<Time>
 * Context.query::<TypeOf>() -> QueryOutput<TypeOf>
 * [Class(x), ]
 * Context.query::<Expression>(File("src/main.kanon")) -> QueryOutput<Expression>
 * enum QueryOutput<T> {
 *   Value(T::Output),
 *   Recursion(QueryID),
 *   ResourceContention(TypeName),
 * }
 * Class<Expression, (Span, Type)>
 * ctx.query<Tokens>(source) -> QueryOutput<Tokens>
 * State (rev1) -> Sate (rev2)
 * TypeOf("x") depends on State (rev1)
 * ctx.equal(a, b)
 * ctx.current() -> QueryID
 * ctx.state::<T, _>() -> State<T, _>
 * ctx.resource::<Time>().read() -> Time
 * ctx.resource::<Time>().write(|time| { ... }) -> ()
 */
