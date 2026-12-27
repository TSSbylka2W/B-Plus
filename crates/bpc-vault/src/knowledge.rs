use crate::knowledge_base::{add_foundation, add_hardware, add_patterns, add_semantics};
use crate::knowledge_errors::add_errors;
use crate::model::Vault;

pub fn builtin_vault() -> Vault {
    let mut vault = Vault::new();
    add_foundation(&mut vault);
    add_semantics(&mut vault);
    add_hardware(&mut vault);
    add_patterns(&mut vault);
    add_errors(&mut vault);
    vault
}
