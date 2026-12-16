#![forbid(unsafe_code)]

mod builtins;
mod error;
mod expr;
mod ids;
mod lower;
mod module;
mod stmt;

pub use error::HirError;
pub use expr::{HirExpr, HirExprKind, HirFieldInit, HirLiteral};
pub use ids::{EnumId, FunctionId, GlobalId, LocalId, StateId, StructId};
pub use lower::lower_program;
pub use module::{
    BuiltinFunction, HirEntry, HirEnum, HirField, HirFire, HirFunction, HirFunctionKind, HirGlobal,
    HirLocal, HirPipeline, HirPipelinePass, HirPipelineResource, HirProgram, HirState,
    HirStateTarget, HirStruct, HirTransition, HirVariant,
};
pub use stmt::{HirArm, HirBlock, HirPattern, HirStmt, HirStmtKind};

#[cfg(test)]
mod hir_tests;
