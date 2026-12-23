use crate::module::{AlgebraMode, NeuroFlags};
use bpc_parser::ast::FunctionItem;

pub struct FunctionFlags {
    pub total: bool,
    pub secret: bool,
    pub algebra: AlgebraMode,
    pub neuro_flags: NeuroFlags,
}

pub fn function_flags(function: &FunctionItem) -> FunctionFlags {
    let total = function
        .attributes
        .iter()
        .any(|attribute| attribute.name == "total");
    let secret = function
        .attributes
        .iter()
        .any(|attribute| attribute.name == "secret");
    let algebra = function
        .attributes
        .iter()
        .find(|attribute| attribute.name == "algebra")
        .map_or(AlgebraMode::None, |attribute| {
            AlgebraMode::from_attribute(attribute.arg.as_deref())
        });
    let neuro = function
        .attributes
        .iter()
        .any(|attribute| attribute.name == "neuro" || attribute.name.starts_with("neuro_"));
    let plastic = function
        .attributes
        .iter()
        .any(|attribute| attribute.name == "plastic")
        || function
            .params
            .iter()
            .any(|param| matches!(param.ty, bpc_parser::ast::TypeExpr::Plastic(_)));
    FunctionFlags {
        total,
        secret,
        algebra,
        neuro_flags: NeuroFlags::from_bools(neuro, plastic),
    }
}
