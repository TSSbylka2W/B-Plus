use crate::neuro_agent_codegen_common::{constant_parts, numeric_type};
use crate::neuro_agent_ir::FlowIr;
use crate::neuro_agent_plan::TaskPlan;
use crate::verify_pool_types::CodeLanguage;

fn atomic_type(ty: &str) -> &'static str {
    match ty.trim() {
        "i8" => "AtomicI8",
        "i16" => "AtomicI16",
        "i32" => "AtomicI32",
        "isize" => "AtomicIsize",
        "u8" => "AtomicU8",
        "u16" => "AtomicU16",
        "u32" => "AtomicU32",
        "u64" => "AtomicU64",
        "usize" => "AtomicUsize",
        _ => "AtomicI64",
    }
}

pub fn global_lines(ir: &FlowIr, language: CodeLanguage) -> Vec<String> {
    let mut lines = Vec::new();
    for (name, ty, value) in &ir.globals {
        match language {
            CodeLanguage::BPlus => {
                lines.push(format!("var {name}: {ty} = {value}"));
            }
            CodeLanguage::Rust => {
                let atomic = atomic_type(ty);
                lines.push(format!(
                    "static {name}: std::sync::atomic::{atomic} = std::sync::atomic::{atomic}::new({value});"
                ));
                lines.push(format!(
                    "fn __bpc_{name}_load() -> {ty} {{ {name}.load(std::sync::atomic::Ordering::Relaxed) }}"
                ));
                lines.push(format!(
                    "fn __bpc_{name}_store(value: {ty}) {{ {name}.store(value, std::sync::atomic::Ordering::Relaxed); }}"
                ));
            }
        }
    }
    lines
}

pub fn const_lines(plan: &TaskPlan, language: CodeLanguage) -> Vec<String> {
    let ty = numeric_type(plan);
    constant_parts(plan)
        .into_iter()
        .map(|(name, value)| {
            let item_ty = if name.starts_with("LENGTH") {
                "usize".to_owned()
            } else {
                ty.clone()
            };
            match language {
                CodeLanguage::BPlus => format!("const {name}: {item_ty} = {value}"),
                CodeLanguage::Rust => format!("const {name}: {item_ty} = {value};"),
            }
        })
        .collect()
}
