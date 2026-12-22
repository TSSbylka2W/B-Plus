use crate::context::Module;
use crate::error::LlvmError;
use bpc_hir::BuiltinFunction;

const MEMCPY_DECL: &str = "declare void @llvm.memcpy.p0.p0.i64(ptr, ptr, i64, i1 immarg)";
const MEMSET_DECL: &str = "declare void @llvm.memset.p0.i64(ptr, i8, i64, i1 immarg)";

fn prof(module: &mut Module) -> String {
    let id = module.branch_weights_node();
    format!(", !prof !{id}")
}

pub fn define(kind: BuiltinFunction, module: &mut Module) -> Result<String, LlvmError> {
    match kind {
        BuiltinFunction::MemAlloc
        | BuiltinFunction::MemAllocZeroed
        | BuiltinFunction::MemFree
        | BuiltinFunction::MemFreeSecret => crate::runtime_alloc::define(kind, module),
        BuiltinFunction::MemMarkSecret => Ok(finish(
            kind,
            vec!["entry:".to_owned(), "  ret i64 0".to_owned()],
        )),
        BuiltinFunction::MemConstEq => Ok(mem_const_eq(module, false)),
        BuiltinFunction::SecretEqCt => Ok(mem_const_eq(module, true)),
        BuiltinFunction::MemCopy => Ok(mem_copy(module)),
        BuiltinFunction::MemSet => Ok(mem_set(module)),
        BuiltinFunction::MemReadU8 => Ok(mem_read(module, false)),
        BuiltinFunction::MemReadI64 => Ok(mem_read(module, true)),
        BuiltinFunction::MemWriteU8 => Ok(mem_write(module, false)),
        BuiltinFunction::MemWriteI64 => Ok(mem_write(module, true)),
        BuiltinFunction::TaintSliceChecked => Ok(crate::runtime_perf::taint_slice_checked()),
        BuiltinFunction::NonceConsume => Ok(finish(
            BuiltinFunction::NonceConsume,
            vec!["entry:".to_owned(), "  ret i64 0".to_owned()],
        )),
        BuiltinFunction::MemFindPattern => Ok(mem_find_pattern(module)),
        BuiltinFunction::MemChecksum32 => Ok(crate::runtime_perf::mem_checksum32()),
        BuiltinFunction::PinCurrentThread => Ok(finish(
            BuiltinFunction::PinCurrentThread,
            vec!["entry:".to_owned(), "  ret i64 0".to_owned()],
        )),
        BuiltinFunction::MonotonicMs => Ok(crate::runtime_perf::monotonic_ms(module)),
        BuiltinFunction::AfXdpOpen
        | BuiltinFunction::AfXdpRecv
        | BuiltinFunction::AfXdpSend
        | BuiltinFunction::AfXdpClose
        | BuiltinFunction::RioOpen
        | BuiltinFunction::RioRecv
        | BuiltinFunction::RioSend
        | BuiltinFunction::RioWait
        | BuiltinFunction::RioClose => Ok(finish(
            kind,
            vec!["entry:".to_owned(), "  ret i64 -1".to_owned()],
        )),
        _ => Err(LlvmError::new(format!(
            "LLVM backend does not support builtin `{}`",
            kind.name()
        ))),
    }
}

pub fn finish(kind: BuiltinFunction, lines: Vec<String>) -> String {
    let mut body = vec![crate::runtime::header(kind)];
    body.extend(lines);
    body.push("}".to_owned());
    body.join("\n")
}

fn mem_const_eq(module: &mut Module, secret: bool) -> String {
    module.require_extern("memcmp", "declare i32 @memcmp(ptr, ptr, i64)");
    let kind = if secret {
        BuiltinFunction::SecretEqCt
    } else {
        BuiltinFunction::MemConstEq
    };
    let prof = prof(module);
    finish(
        kind,
        vec![
            "entry:".to_owned(),
            "  %neg = icmp slt i64 %a2, 0".to_owned(),
            format!("  br i1 %neg, label %fail, label %compare{prof}"),
            "compare:".to_owned(),
            "  %cmp = call i32 @memcmp(ptr %a0, ptr %a1, i64 %a2)".to_owned(),
            "  %same = icmp eq i32 %cmp, 0".to_owned(),
            "  %result = zext i1 %same to i64".to_owned(),
            "  ret i64 %result".to_owned(),
            "fail:".to_owned(),
            "  ret i64 0".to_owned(),
        ],
    )
}

fn mem_copy(module: &mut Module) -> String {
    module.require_intrinsic("llvm.memcpy.p0.p0.i64", MEMCPY_DECL);
    let prof = prof(module);
    finish(
        BuiltinFunction::MemCopy,
        vec![
            "entry:".to_owned(),
            "  %neg = icmp slt i64 %a2, 0".to_owned(),
            format!("  br i1 %neg, label %fail, label %copy{prof}"),
            "copy:".to_owned(),
            "  call void @llvm.memcpy.p0.p0.i64(ptr %a0, ptr %a1, i64 %a2, i1 false)".to_owned(),
            "  ret i64 %a2".to_owned(),
            "fail:".to_owned(),
            "  ret i64 -1".to_owned(),
        ],
    )
}

fn mem_set(module: &mut Module) -> String {
    module.require_intrinsic("llvm.memset.p0.i64", MEMSET_DECL);
    let prof = prof(module);
    finish(
        BuiltinFunction::MemSet,
        vec![
            "entry:".to_owned(),
            "  %neg = icmp slt i64 %a2, 0".to_owned(),
            format!("  br i1 %neg, label %fail, label %fill{prof}"),
            "fill:".to_owned(),
            "  %byte = trunc i64 %a1 to i8".to_owned(),
            "  call void @llvm.memset.p0.i64(ptr %a0, i8 %byte, i64 %a2, i1 false)".to_owned(),
            "  ret i64 %a2".to_owned(),
            "fail:".to_owned(),
            "  ret i64 -1".to_owned(),
        ],
    )
}

fn mem_read(module: &mut Module, wide: bool) -> String {
    let kind = if wide {
        BuiltinFunction::MemReadI64
    } else {
        BuiltinFunction::MemReadU8
    };
    let lines = if wide {
        vec![
            "  %ptr = getelementptr inbounds i8, ptr %a0, i64 %a1".to_owned(),
            "  %value = load i64, ptr %ptr, align 1".to_owned(),
            "  ret i64 %value".to_owned(),
        ]
    } else {
        vec![
            "  %ptr = getelementptr inbounds i8, ptr %a0, i64 %a1".to_owned(),
            "  %byte = load i8, ptr %ptr, align 1".to_owned(),
            "  %value = zext i8 %byte to i64".to_owned(),
            "  ret i64 %value".to_owned(),
        ]
    };
    let prof = prof(module);
    let mut body = vec![
        "entry:".to_owned(),
        "  %neg = icmp slt i64 %a1, 0".to_owned(),
        format!("  br i1 %neg, label %fail, label %read{prof}"),
        "read:".to_owned(),
    ];
    body.extend(lines);
    body.push("fail:".to_owned());
    body.push("  ret i64 -1".to_owned());
    finish(kind, body)
}

fn mem_write(module: &mut Module, wide: bool) -> String {
    let kind = if wide {
        BuiltinFunction::MemWriteI64
    } else {
        BuiltinFunction::MemWriteU8
    };
    let store = if wide {
        vec![
            "  %ptr = getelementptr inbounds i8, ptr %a0, i64 %a1".to_owned(),
            "  store i64 %a2, ptr %ptr, align 1".to_owned(),
            "  ret i64 0".to_owned(),
        ]
    } else {
        vec![
            "  %ptr = getelementptr inbounds i8, ptr %a0, i64 %a1".to_owned(),
            "  %byte = trunc i64 %a2 to i8".to_owned(),
            "  store i8 %byte, ptr %ptr, align 1".to_owned(),
            "  ret i64 0".to_owned(),
        ]
    };
    let prof = prof(module);
    let mut body = vec![
        "entry:".to_owned(),
        "  %neg = icmp slt i64 %a1, 0".to_owned(),
        format!("  br i1 %neg, label %fail, label %write{prof}"),
        "write:".to_owned(),
    ];
    body.extend(store);
    body.push("fail:".to_owned());
    body.push("  ret i64 -1".to_owned());
    finish(kind, body)
}

fn mem_find_pattern(module: &mut Module) -> String {
    let prof = prof(module);
    finish(
        BuiltinFunction::MemFindPattern,
        vec![
            "entry:".to_owned(),
            "  %ptr = inttoptr i64 %a0 to ptr".to_owned(),
            "  %pat = inttoptr i64 %a2 to ptr".to_owned(),
            "  %lenbad = icmp sle i64 %a1, 0".to_owned(),
            "  %patbad = icmp sle i64 %a3, 0".to_owned(),
            "  %toobig = icmp sgt i64 %a3, %a1".to_owned(),
            "  %bad1 = or i1 %lenbad, %patbad".to_owned(),
            "  %bad = or i1 %bad1, %toobig".to_owned(),
            format!("  br i1 %bad, label %notfound, label %init{prof}"),
            "init:".to_owned(),
            "  %limit = sub i64 %a1, %a3".to_owned(),
            "  br label %outer".to_owned(),
            "outer:".to_owned(),
            "  %i = phi i64 [0, %init], [%inext, %next]".to_owned(),
            "  %done = icmp sgt i64 %i, %limit".to_owned(),
            "  br i1 %done, label %notfound, label %inner".to_owned(),
            "inner:".to_owned(),
            "  %j = phi i64 [0, %outer], [%jnext, %cont]".to_owned(),
            "  %jdone = icmp eq i64 %j, %a3".to_owned(),
            "  br i1 %jdone, label %found, label %cmp".to_owned(),
            "cmp:".to_owned(),
            "  %at = add i64 %i, %j".to_owned(),
            "  %hp = getelementptr inbounds i8, ptr %ptr, i64 %at".to_owned(),
            "  %np = getelementptr inbounds i8, ptr %pat, i64 %j".to_owned(),
            "  %hc = load i8, ptr %hp, align 1".to_owned(),
            "  %nc = load i8, ptr %np, align 1".to_owned(),
            "  %same = icmp eq i8 %hc, %nc".to_owned(),
            "  br i1 %same, label %cont, label %next".to_owned(),
            "cont:".to_owned(),
            "  %jnext = add i64 %j, 1".to_owned(),
            "  br label %inner".to_owned(),
            "next:".to_owned(),
            "  %inext = add i64 %i, 1".to_owned(),
            "  br label %outer".to_owned(),
            "found:".to_owned(),
            "  ret i64 %i".to_owned(),
            "notfound:".to_owned(),
            "  ret i64 -1".to_owned(),
        ],
    )
}
