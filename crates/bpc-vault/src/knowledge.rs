use crate::knowledge_base::{add_foundation, add_hardware, add_patterns, add_semantics};
use crate::knowledge_canonical::add_canonical_fixes;
use crate::knowledge_errors::add_errors;
use crate::knowledge_opt::{add_math_laws, add_optimizations};
use crate::knowledge_stdlib::add_stdlib;
use crate::knowledge_stdlib_full::add_stdlib_full;
use crate::model::Vault;
use crate::primitives::add_primitives;
use crate::subsystems::add_subsystems;

pub fn builtin_vault() -> Vault {
    let mut vault = Vault::new();
    vault.ensure_root();
    add_foundation(&mut vault);
    add_semantics(&mut vault);
    add_hardware(&mut vault);
    add_patterns(&mut vault);
    add_optimizations(&mut vault);
    add_math_laws(&mut vault);
    add_errors(&mut vault);
    add_canonical_fixes(&mut vault);
    add_subsystems(&mut vault);
    add_primitives(&mut vault);
    add_stdlib(&mut vault);
    add_stdlib_full(&mut vault);
    vault
}
