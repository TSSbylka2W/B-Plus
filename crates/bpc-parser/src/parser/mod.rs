mod attr;
mod closure;
mod expr;
mod expr_asm;
mod expr_match;
mod expr_ops;
mod expr_primary;
mod expr_when;
mod fixes;
mod import_item;
mod item;
mod item_clauses;
mod item_field;
mod item_prefix;
mod item_trait;
mod names;
mod neuro;
mod neuro_bits;
mod neuro_decl;
mod neuro_gen;
mod neuro_soa;
mod neuro_soma;
mod neuro_spike;
mod pattern;
mod pipe;
mod stmt;
mod test_item;
mod ty;
mod ty_range;

use crate::ast::{Program, TestItem};
use bpc_diagnostics::{ByteSpan, Diagnostic, Fix, Severity, Stage};
use bpc_lexer::{Lexer, Token, TokenKind};
use fixes::missing_delimiter_fix;

pub type ParseResult<T> = Result<T, ()>;

const MAX_PARSE_DEPTH: usize = 128;

pub struct Parser {
    source: String,
    file: String,
    tokens: Vec<Token>,
    position: usize,
    errors: Vec<Diagnostic>,
    allow_struct_literal: bool,
    tests: Vec<TestItem>,
    pending_functions: Vec<crate::ast::Item>,
    neuro_leaky: Vec<neuro::LeakyInfo>,
    neuro_somas: Vec<String>,
    neuro_osc: Vec<(String, String)>,
    plastic_params: Vec<neuro::PlasticParam>,
    neuro_injected: std::collections::BTreeSet<String>,
    neuro_base: u32,
    neuro_span: u32,
    closure_counter: usize,
    async_depth: usize,
    depth: usize,
}
mod mod_ext1;
