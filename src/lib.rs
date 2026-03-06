#![feature(
    iterator_try_collect,
    gen_blocks,
    formatting_options,
    try_trait_v2,
    decl_macro,
    option_reference_flattening,
    explicit_tail_calls,
    tuple_trait,
    unboxed_closures
)]
#![warn(clippy::all)]
#![allow(clippy::match_like_matches_macro)]

use derive_more::Display;
use ordered_float::OrderedFloat;
use std::{fmt::Debug, hash::Hash, sync::Arc};

use crate::ctx::{Children, Class, Node, SExpr};

pub mod arena;
pub mod ctx;
pub mod error;
pub mod parser;
pub mod reload;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Display)]
#[display("Var({:#})", _0)]
pub struct Variable(String);

#[derive(Clone, Hash, PartialEq, Eq)]
pub enum Expression {
    Float(OrderedFloat<f64>),
    Neg(Class),
    Add {
        left: Class,
        right: Class,
    },
    Subtract {
        minuend: Class,
        subtrahend: Class,
    },
    Multiply {
        left: Class,
        right: Class,
    },
    Divide {
        numerator: Class,
        denominator: Class,
    },
    Power {
        base: Class,
        exponent: Class,
    },
    Log {
        base: Class,
        argument: Class,
    },
    Root {
        degree: Class,
        radicand: Class,
    },
    Application {
        function: Class,
        argument: Class,
    },
    Variable(Arc<str>),
}

impl Debug for Expression {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Neg(val) => write!(f, "Neg({:?})", val),
            Self::Float(val) => write!(f, "Float({})", val),
            Self::Add { left, right } => write!(f, "Add({:?}, {:?})", left, right),
            Self::Subtract {
                minuend,
                subtrahend,
            } => {
                write!(f, "Subtract({:?}, {:?})", minuend, subtrahend)
            }
            Self::Multiply { left, right } => write!(f, "Multiply({:?}, {:?})", left, right),
            Self::Divide {
                numerator,
                denominator,
            } => {
                write!(f, "Divide({:?}, {:?})", numerator, denominator)
            }
            Self::Power { base, exponent } => write!(f, "Power({:?}, {:?})", base, exponent),
            Self::Log { base, argument } => write!(f, "Log({:?}, {:?})", base, argument),
            Self::Root { degree, radicand } => write!(f, "Root({:?}, {:?})", degree, radicand),
            Self::Variable(v) => write!(f, "Variable({:?})", v),
            Self::Application { function, argument } => {
                write!(f, "Application({:?}, {:?})", function, argument)
            }
        }
    }
}

impl Node for Expression {}

impl Children for Expression {
    fn children(&self) -> impl Iterator<Item = Class> {
        gen {
            match self {
                Self::Add { left: a, right: b }
                | Self::Divide {
                    numerator: a,
                    denominator: b,
                }
                | Self::Multiply { left: a, right: b }
                | Self::Log {
                    base: a,
                    argument: b,
                }
                | Self::Subtract {
                    minuend: a,
                    subtrahend: b,
                }
                | Self::Power {
                    base: a,
                    exponent: b,
                }
                | Self::Root {
                    degree: a,
                    radicand: b,
                }
                | Self::Application {
                    function: a,
                    argument: b,
                } => {
                    yield *a;
                    yield *b;
                }
                Self::Neg(val) => {
                    yield *val;
                }
                Self::Float(_) | Self::Variable(_) => {}
            }
        }
    }

    fn children_mut(&mut self) -> impl Iterator<Item = &mut Class> {
        gen {
            match self {
                Self::Add { left: a, right: b }
                | Self::Divide {
                    numerator: a,
                    denominator: b,
                }
                | Self::Multiply { left: a, right: b }
                | Self::Log {
                    base: a,
                    argument: b,
                }
                | Self::Subtract {
                    minuend: a,
                    subtrahend: b,
                }
                | Self::Power {
                    base: a,
                    exponent: b,
                }
                | Self::Root {
                    degree: a,
                    radicand: b,
                }
                | Self::Application {
                    function: a,
                    argument: b,
                } => {
                    yield a;
                    yield b;
                }
                Self::Neg(val) => {
                    yield val;
                }
                Self::Float(_) | Self::Variable(_) => {}
            }
        }
    }
}

impl SExpr for Expression {
    const DATA: bool = false;

    fn head(&self) -> String {
        match self {
            Self::Neg { .. } => "-".to_string(),
            Self::Add { .. } => "+".to_string(),
            Self::Subtract { .. } => "-".to_string(),
            Self::Multiply { .. } => "*".to_string(),
            Self::Divide { .. } => "/".to_string(),
            Self::Power { .. } => "^".to_string(),
            Self::Log { .. } => "log".to_string(),
            Self::Root { .. } => "root".to_string(),
            Self::Float(f) => f.to_string(),
            Self::Variable(v) => v.to_string(),
            Self::Application { .. } => "apply".to_string(),
        }
    }
}
