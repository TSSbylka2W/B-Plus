use crate::context::Module;
use crate::error::LlvmError;
use bpc_hir::BuiltinFunction;

const MEMCPY_DECL: &str = "declare void @llvm.memcpy.p0.p0.i64(ptr, ptr, i64, i1 immarg)";
const MEMMOVE_DECL: &str = "declare void @llvm.memmove.p0.p0.i64(ptr, ptr, i64, i1 immarg)";

pub fn define(kind: BuiltinFunction, module: &mut Module) -> Result<String, LlvmError> {
    match kind {
        BuiltinFunction::StrConcat => Ok(str_concat(module)),
        BuiltinFunction::I64ToString => Ok(i64_to_string(module)),
        _ => Err(LlvmError::new(format!(
            "string runtime cannot define `{}`",
            kind.name()
        ))),
    }
}

fn str_concat(module: &mut Module) -> String {
    let prof = {
        let id = module.branch_weights_node();
        format!(", !prof !{id}")
    };
    module.require_extern("bpc_c_strlen", "declare i64 @bpc_c_strlen(ptr)");
    module.mark_runtime(BuiltinFunction::MemAlloc);
    module.require_intrinsic("llvm.memcpy.p0.p0.i64", MEMCPY_DECL);
    concat_lines(
        BuiltinFunction::StrConcat,
        vec![
            "entry:".to_owned(),
            "  %left_len = call i64 @bpc_c_strlen(ptr %a0)".to_owned(),
            "  %right_len = call i64 @bpc_c_strlen(ptr %a1)".to_owned(),
            "  %sum = add i64 %left_len, %right_len".to_owned(),
            "  %size = add i64 %sum, 1".to_owned(),
            "  %buffer = call fastcc ptr @bpc_rt_mem_alloc(i64 %size)".to_owned(),
            "  %failed = icmp eq ptr %buffer, null".to_owned(),
            format!("  br i1 %failed, label %fail, label %copy{prof}"),
            "copy:".to_owned(),
            "  call void @llvm.memcpy.p0.p0.i64(ptr %buffer, ptr %a0, i64 %left_len, i1 false)"
                .to_owned(),
            "  %tail = getelementptr inbounds i8, ptr %buffer, i64 %left_len".to_owned(),
            "  call void @llvm.memcpy.p0.p0.i64(ptr %tail, ptr %a1, i64 %right_len, i1 false)"
                .to_owned(),
            "  %end = getelementptr inbounds i8, ptr %tail, i64 %right_len".to_owned(),
            "  store i8 0, ptr %end, align 1".to_owned(),
            "  ret ptr %buffer".to_owned(),
            "fail:".to_owned(),
            "  ret ptr null".to_owned(),
        ],
    )
}

fn i64_to_string(module: &mut Module) -> String {
    let prof = {
        let id = module.branch_weights_node();
        format!(", !prof !{id}")
    };
    module.mark_runtime(BuiltinFunction::MemAlloc);
    module.require_intrinsic("llvm.memmove.p0.p0.i64", MEMMOVE_DECL);
    concat_lines(
        BuiltinFunction::I64ToString,
        vec![
            "entry:".to_owned(),
            "  %buffer = call fastcc ptr @bpc_rt_mem_alloc(i64 24)".to_owned(),
            "  %failed = icmp eq ptr %buffer, null".to_owned(),
            format!("  br i1 %failed, label %fail, label %init{prof}"),
            "init:".to_owned(),
            "  %end = getelementptr inbounds i8, ptr %buffer, i64 24".to_owned(),
            "  %nul = getelementptr inbounds i8, ptr %end, i64 -1".to_owned(),
            "  store i8 0, ptr %nul, align 1".to_owned(),
            "  %negative = icmp slt i64 %a0, 0".to_owned(),
            "  %negated = sub i64 0, %a0".to_owned(),
            "  %magnitude = select i1 %negative, i64 %negated, i64 %a0".to_owned(),
            "  %zero = icmp eq i64 %a0, 0".to_owned(),
            "  br i1 %zero, label %zero_case, label %loop".to_owned(),
            "zero_case:".to_owned(),
            "  %zero_digit = getelementptr inbounds i8, ptr %end, i64 -2".to_owned(),
            "  store i8 48, ptr %zero_digit, align 1".to_owned(),
            "  br label %finish".to_owned(),
            "loop:".to_owned(),
            "  %value = phi i64 [ %magnitude, %init ], [ %next, %loop ]".to_owned(),
            "  %cursor = phi ptr [ %nul, %init ], [ %digit_pos, %loop ]".to_owned(),
            "  %digit = urem i64 %value, 10".to_owned(),
            "  %code = add i64 %digit, 48".to_owned(),
            "  %byte = trunc i64 %code to i8".to_owned(),
            "  %digit_pos = getelementptr inbounds i8, ptr %cursor, i64 -1".to_owned(),
            "  store i8 %byte, ptr %digit_pos, align 1".to_owned(),
            "  %next = udiv i64 %value, 10".to_owned(),
            "  %more = icmp ne i64 %next, 0".to_owned(),
            "  br i1 %more, label %loop, label %sign".to_owned(),
            "sign:".to_owned(),
            "  br i1 %negative, label %add_sign, label %done".to_owned(),
            "add_sign:".to_owned(),
            "  %sign_pos = getelementptr inbounds i8, ptr %digit_pos, i64 -1".to_owned(),
            "  store i8 45, ptr %sign_pos, align 1".to_owned(),
            "  br label %done".to_owned(),
            "done:".to_owned(),
            "  %result = phi ptr [ %digit_pos, %sign ], [ %sign_pos, %add_sign ]".to_owned(),
            "  br label %finish".to_owned(),
            "finish:".to_owned(),
            "  %start = phi ptr [ %zero_digit, %zero_case ], [ %result, %done ]".to_owned(),
            "  %start_i = ptrtoint ptr %start to i64".to_owned(),
            "  %base_i = ptrtoint ptr %buffer to i64".to_owned(),
            "  %offset = sub i64 %start_i, %base_i".to_owned(),
            "  %len = sub i64 24, %offset".to_owned(),
            "  call void @llvm.memmove.p0.p0.i64(ptr %buffer, ptr %start, i64 %len, i1 false)"
                .to_owned(),
            "  ret ptr %buffer".to_owned(),
            "fail:".to_owned(),
            "  ret ptr null".to_owned(),
        ],
    )
}

fn concat_lines(kind: BuiltinFunction, lines: Vec<String>) -> String {
    let mut body = vec![crate::runtime::header(kind)];
    body.extend(lines);
    body.push("}".to_owned());
    body.join("\n")
}
