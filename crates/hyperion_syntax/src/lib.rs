//! Source text to tokens. The lexer is total: any text gives a token list and the errors found in
//! it, so one run reports every one.

#![no_std]

extern crate alloc;
#[cfg(test)]
extern crate std;

mod error;
mod escape;
mod lexer;
mod number;
mod number_type;
mod token;
mod tokens;

pub use crate::error::{SyntaxError, SyntaxErrorKind};
pub use crate::number_type::{BitWidth, FloatType, IntType, NumberType, Signedness};
pub use crate::token::{Token, TokenId, TokenKind};
pub use crate::tokens::Tokens;
