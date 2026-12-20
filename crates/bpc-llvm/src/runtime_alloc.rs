use crate::context::Module;
use crate::error::LlvmError;
use bpc_hir::BuiltinFunction;

const MEMSET_DECL: &str = "declare void @llvm.memset.p0.i64(ptr, i8, i64, i1 immarg)";

pub fn define(kind: BuiltinFunction, module: &mut Module) -> Result<String, LlvmError> {
    match kind {
        BuiltinFunction::MemAlloc => Ok(mem_alloc(module, false)),
        BuiltinFunction::MemAllocZeroed => Ok(mem_alloc(module, true)),
        BuiltinFunction::MemFree => Ok(mem_free(module)),
        BuiltinFunction::MemFreeSecret => Ok(mem_free_secret(module)),
        _ => Err(LlvmError::new(format!(
            "aligned allocator cannot define `{}`",
            kind.name()
        ))),
    }
}

fn alloc_lines(module: &mut Module, zeroed: bool) -> Vec<String> {
    let call = if module.is_windows() {
        module.require_extern("_aligned_malloc", "declare ptr @_aligned_malloc(i64, i64)");
        vec!["  %ptr = call ptr @_aligned_malloc(i64 %a0, i64 64)".to_owned()]
    } else {
        module.require_extern("aligned_alloc", "declare ptr @aligned_alloc(i64, i64)");
        vec![
            "  %size = add i64 %a0, 63".to_owned(),
            "  %rounded = and i64 %size, -64".to_owned(),
            "  %ptr = call ptr @aligned_alloc(i64 64, i64 %rounded)".to_owned(),
        ]
    };
    let mut lines = vec![
        "entry:".to_owned(),
        "  %ok = icmp sgt i64 %a0, 0".to_owned(),
        "  br i1 %ok, label %alloc, label %fail".to_owned(),
        "alloc:".to_owned(),
    ];
    lines.extend(call);
    if zeroed {
        module.require_intrinsic("llvm.memset.p0.i64", MEMSET_DECL);
        lines.push("  %empty = icmp eq ptr %ptr, null".to_owned());
        lines.push("  br i1 %empty, label %fail, label %clear".to_owned());
        lines.push("clear:".to_owned());
        lines.push("  call void @llvm.memset.p0.i64(ptr %ptr, i8 0, i64 %a0, i1 false)".to_owned());
    }
    lines.push("  ret ptr %ptr".to_owned());
    lines.push("fail:".to_owned());
    lines.push("  ret ptr null".to_owned());
    lines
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
    let target = if module.is_windows() {
        "_aligned_free"
    } else {
        "free"
    };
    module.require_extern(target, &format!("declare void @{target}(ptr)"));
    crate::runtime_mem::finish(
        BuiltinFunction::MemFree,
        vec![
            "entry:".to_owned(),
            "  %empty = icmp eq ptr %a0, null".to_owned(),
            "  br i1 %empty, label %done, label %release".to_owned(),
            "release:".to_owned(),
            format!("  call void @{target}(ptr %a0)"),
            "  br label %done".to_owned(),
            "done:".to_owned(),
            "  ret i64 0".to_owned(),
        ],
    )
}

fn mem_free_secret(module: &mut Module) -> String {
    module.require_intrinsic("llvm.memset.p0.i64", MEMSET_DECL);
    crate::runtime_mem::finish(
        BuiltinFunction::MemFreeSecret,
        vec![
            "entry:".to_owned(),
            "  %empty = icmp eq ptr %a0, null".to_owned(),
            "  %neg = icmp slt i64 %a1, 0".to_owned(),
            "  %bad = or i1 %empty, %neg".to_owned(),
            "  br i1 %bad, label %fail, label %clear".to_owned(),
            "clear:".to_owned(),
            "  call void @llvm.memset.p0.i64(ptr %a0, i8 0, i64 %a1, i1 false)".to_owned(),
            "  ret i64 0".to_owned(),
            "fail:".to_owned(),
            "  ret i64 -1".to_owned(),
        ],
    )
}
