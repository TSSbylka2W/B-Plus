use crate::context::Module;
use crate::error::LlvmError;
use bpc_hir::BuiltinFunction;

const ALLOC_DECL: &str = "declare ptr @bpc_c_alloc(i64)";
const ALLOC_ZEROED_DECL: &str = "declare ptr @bpc_c_alloc_zeroed(i64)";
const FREE_DECL: &str = "declare void @bpc_c_free(ptr)";
const MEMSET_DECL: &str = "declare void @llvm.memset.p0.i64(ptr, i8, i64, i1 immarg)";

pub fn define(kind: BuiltinFunction, module: &mut Module) -> Result<String, LlvmError> {
    match kind {
        BuiltinFunction::MemAlloc => Ok(mem_alloc(module, false)),
        BuiltinFunction::MemAllocZeroed => Ok(mem_alloc(module, true)),
        BuiltinFunction::MemFree => Ok(mem_free(module)),
        BuiltinFunction::MemFreeSecret => Ok(mem_free_secret(module)),
        _ => Err(LlvmError::new(format!(
            "heap allocator cannot define `{}`",
            kind.name()
        ))),
    }
}

fn alloc_lines(module: &mut Module, zeroed: bool) -> Vec<String> {
    module.require_extern("bpc_c_free", FREE_DECL);
    let request = if zeroed {
        module.require_extern("bpc_c_alloc_zeroed", ALLOC_ZEROED_DECL);
        "  %raw = call ptr @bpc_c_alloc_zeroed(i64 %a0)"
    } else {
        module.require_extern("bpc_c_alloc", ALLOC_DECL);
        "  %raw = call ptr @bpc_c_alloc(i64 %a0)"
    };
    let prof = {
        let id = module.branch_weights_node();
        format!(", !prof !{id}")
    };
    vec![
        "entry:".to_owned(),
        "  %ok = icmp sgt i64 %a0, 0".to_owned(),
        format!("  br i1 %ok, label %alloc, label %fail{prof}"),
        "alloc:".to_owned(),
        request.to_owned(),
        "  %empty = icmp eq ptr %raw, null".to_owned(),
        format!("  br i1 %empty, label %fail, label %done{prof}"),
        "done:".to_owned(),
        "  ret ptr %raw".to_owned(),
        "fail:".to_owned(),
        "  ret ptr null".to_owned(),
    ]
}

fn mem_alloc(module: &mut Module, zeroed: bool) -> String {
    let kind = if zeroed {
        BuiltinFunction::MemAllocZeroed
    } else {
        BuiltinFunction::MemAlloc
    };
    crate::runtime_mem::finish(kind, alloc_lines(module, zeroed))
}

fn mem_free(module: &mut Module) -> String {
    module.require_extern("bpc_c_free", FREE_DECL);
    crate::runtime_mem::finish(
        BuiltinFunction::MemFree,
        vec![
            "entry:".to_owned(),
            "  call void @bpc_c_free(ptr %a0)".to_owned(),
            "  ret i64 0".to_owned(),
        ],
    )
}

fn mem_free_secret(module: &mut Module) -> String {
    module.require_intrinsic("llvm.memset.p0.i64", MEMSET_DECL);
    let prof = {
        let id = module.branch_weights_node();
        format!(", !prof !{id}")
    };
    crate::runtime_mem::finish(
        BuiltinFunction::MemFreeSecret,
        vec![
            "entry:".to_owned(),
            "  %empty = icmp eq ptr %a0, null".to_owned(),
            "  %neg = icmp slt i64 %a1, 0".to_owned(),
            "  %bad = or i1 %empty, %neg".to_owned(),
            format!("  br i1 %bad, label %fail, label %clear{prof}"),
            "clear:".to_owned(),
            "  call void @llvm.memset.p0.i64(ptr %a0, i8 0, i64 %a1, i1 false)".to_owned(),
            "  ret i64 0".to_owned(),
            "fail:".to_owned(),
            "  ret i64 -1".to_owned(),
        ],
    )
}
