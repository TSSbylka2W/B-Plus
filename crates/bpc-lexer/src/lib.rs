#![forbid(unsafe_code)]

pub mod cursor;
pub mod keyword;
mod kind_methods;
mod kind_name;
pub mod lexer;
mod lexer_punctuation;
pub mod literal;
pub mod token;
pub mod token_kind;

pub use lexer::Lexer;
pub use token::Token;
pub use token_kind::TokenKind;

#[cfg(test)]
mod lexer_tests;
