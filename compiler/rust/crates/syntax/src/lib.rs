//! Source text to tokens and to a tree. Both steps are total: any text gives tokens, a tree and
//! the errors found in it, so one run reports every one.

#![no_std]

extern crate alloc;
#[cfg(test)]
extern crate std;

mod ast;
mod error;
mod escape;
mod function;
mod hidden;
mod lexer;
mod name;
mod node;
mod number;
mod number_literal;
mod number_type;
mod parser;
mod token;
mod tokens;

pub use crate::ast::Ast;
pub use crate::error::{Expected, SyntaxError, SyntaxErrorKind};
pub use crate::function::Function;
pub use crate::name::is_name;
pub use crate::node::{
    Asyncness, BinaryOp, Capture, EffectForm, Linkage, Mutability, Node, NodeId, NodeList,
    RangeLimits, Safety, TestKind, UnaryOp, Visibility,
};
pub use crate::number_literal::NumberLiteral;
pub use crate::number_type::{BitWidth, FloatType, IntType, NumberType, Signedness};
pub use crate::token::{Token, TokenId, TokenKind};
pub use crate::tokens::Tokens;
