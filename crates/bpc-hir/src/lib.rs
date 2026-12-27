#![forbid(unsafe_code)]

mod builtins;
mod builtins_lookup;
mod builtins_names;
mod error;
mod expr;
mod ids;
mod lower;
mod module;
mod stmt;

pub use error::HirError;
pub use expr::{HirExpr, HirExprKind, HirFieldInit, HirLiteral};
pub use ids::{EnumId, FunctionId, GlobalId, LocalId, StateId, StructId};
pub use lower::{
    lower_program, lower_program_with_proven_indices, lower_program_with_providers,
};
pub use module::{
    AlgebraMode, BuiltinFunction, HirEntry, HirEnum, HirField, HirFire, HirFunction,
    HirFunctionKind, HirGlobal, HirLocal, HirPipeline, HirPipelinePass, HirPipelineResource,
    HirProgram, HirState, HirStateTarget, HirStruct, HirTransition, HirVariant, NeuroFlags,
    SYSTEM_BUILTINS,
};
pub use stmt::{HirArm, HirBlock, HirPattern, HirStmt, HirStmtKind};

#[cfg(test)]
mod hir_tests;
