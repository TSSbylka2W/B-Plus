use crate::context::Module;
use crate::error::LlvmError;
use bpc_hir::BuiltinFunction;

pub fn define(kind: BuiltinFunction, module: &mut Module) -> Result<String, LlvmError> {
    let text = match kind {
        BuiltinFunction::Print => print(module),
        BuiltinFunction::PrintI64 => print_i64(module),
        BuiltinFunction::PrintBool => print_bool(module),
        BuiltinFunction::Len => len(),
        BuiltinFunction::Strlen => strlen(module),
        BuiltinFunction::Strcmp => strcmp(module),
        BuiltinFunction::AbsI64 => abs_i64(),
        BuiltinFunction::CtzI64 => ctz_i64(module),
        BuiltinFunction::MinI64 => min_i64(),
        BuiltinFunction::MaxI64 => max_i64(),
        BuiltinFunction::ReadI64 => read_i64(module),
        BuiltinFunction::ReadLine => read_line(module),
        BuiltinFunction::Assert => assert(module),
        _ => {
            return Err(LlvmError::new(format!(
                "LLVM backend does not support builtin `{}`",
                kind.name()
            )));
        }
    };
    Ok(text)
}

fn finish(kind: BuiltinFunction, lines: Vec<String>) -> String {
    let mut body = vec![crate::runtime::header(kind)];
    body.extend(lines);
    body.push("}".to_owned());
    body.join("\n")
}

fn print(module: &mut Module) -> String {
    module.require_extern("bpc_c_print_str", "declare i64 @bpc_c_print_str(ptr)");
    finish(
        BuiltinFunction::Print,
        vec![
            "entry:".to_owned(),
            "  %shown = call i64 @bpc_c_print_str(ptr %a0)".to_owned(),
            "  ret i64 0".to_owned(),
        ],
    )
}

fn print_i64(module: &mut Module) -> String {
    module.require_extern("bpc_c_print_i64", "declare i64 @bpc_c_print_i64(i64)");
    finish(
        BuiltinFunction::PrintI64,
        vec![
            "entry:".to_owned(),
            "  %shown = call i64 @bpc_c_print_i64(i64 %a0)".to_owned(),
            "  ret i64 0".to_owned(),
        ],
    )
}

fn print_bool(module: &mut Module) -> String {
    module.require_extern("bpc_c_print_bool", "declare i64 @bpc_c_print_bool(i64)");
    finish(
        BuiltinFunction::PrintBool,
        vec![
            "entry:".to_owned(),
            "  %shown = call i64 @bpc_c_print_bool(i64 %a0)".to_owned(),
            "  ret i64 0".to_owned(),
        ],
    )
}

fn len() -> String {
    finish(
        BuiltinFunction::Len,
        vec![
            "entry:".to_owned(),
            "  %lenp = getelementptr i8, ptr %a0, i64 8".to_owned(),
            "  %len = load i64, ptr %lenp, align 1".to_owned(),
            "  ret i64 %len".to_owned(),
        ],
    )
}

fn strlen(module: &mut Module) -> String {
    module.require_extern("bpc_c_strlen", "declare i64 @bpc_c_strlen(ptr)");
    finish(
        BuiltinFunction::Strlen,
        vec![
            "entry:".to_owned(),
            "  %len = call i64 @bpc_c_strlen(ptr %a0)".to_owned(),
            "  ret i64 %len".to_owned(),
        ],
    )
}

fn strcmp(module: &mut Module) -> String {
    module.require_extern("bpc_c_strcmp", "declare i32 @bpc_c_strcmp(ptr, ptr)");
    finish(
        BuiltinFunction::Strcmp,
        vec![
            "entry:".to_owned(),
            "  %raw = call i32 @bpc_c_strcmp(ptr %a0, ptr %a1)".to_owned(),
            "  %wide = sext i32 %raw to i64".to_owned(),
            "  ret i64 %wide".to_owned(),
        ],
    )
}

fn abs_i64() -> String {
    finish(
        BuiltinFunction::AbsI64,
        vec![
            "entry:".to_owned(),
            "  %neg = icmp slt i64 %a0, 0".to_owned(),
            "  %zeroed = sub i64 0, %a0".to_owned(),
            "  %abs = select i1 %neg, i64 %zeroed, i64 %a0".to_owned(),
            "  ret i64 %abs".to_owned(),
        ],
    )
}

fn ctz_i64(module: &mut Module) -> String {
    module.require_intrinsic(
        "llvm.cttz.i64",
        "declare i64 @llvm.cttz.i64(i64, i1 immarg)",
    );
    finish(
        BuiltinFunction::CtzI64,
        vec![
            "entry:".to_owned(),
            "  %count = call i64 @llvm.cttz.i64(i64 %a0, i1 false)".to_owned(),
            "  ret i64 %count".to_owned(),
        ],
    )
}

fn min_i64() -> String {
    finish(
        BuiltinFunction::MinI64,
        vec![
            "entry:".to_owned(),
            "  %less = icmp sle i64 %a0, %a1".to_owned(),
            "  %min = select i1 %less, i64 %a0, i64 %a1".to_owned(),
            "  ret i64 %min".to_owned(),
        ],
    )
}

fn max_i64() -> String {
    finish(
        BuiltinFunction::MaxI64,
        vec![
            "entry:".to_owned(),
            "  %more = icmp sge i64 %a0, %a1".to_owned(),
            "  %max = select i1 %more, i64 %a0, i64 %a1".to_owned(),
            "  ret i64 %max".to_owned(),
        ],
    )
}

fn read_i64(module: &mut Module) -> String {
    module.require_extern("bpc_c_getchar", "declare i32 @bpc_c_getchar()");
    finish(
        BuiltinFunction::ReadI64,
        vec![
            "entry:".to_owned(),
            "  br label %loop".to_owned(),
            "loop:".to_owned(),
            "  %i = phi i64 [ 0, %entry ], [ %i_next, %cont ]".to_owned(),
            "  %acc = phi i64 [ 0, %entry ], [ %acc_next, %cont ]".to_owned(),
            "  %neg = phi i32 [ 0, %entry ], [ %neg_next, %cont ]".to_owned(),
            "  %seen = phi i32 [ 0, %entry ], [ %seen_next, %cont ]".to_owned(),
            "  %ch = call i32 @bpc_c_getchar()".to_owned(),
            "  %is_eof = icmp eq i32 %ch, -1".to_owned(),
            "  br i1 %is_eof, label %done, label %loop_end".to_owned(),
            "loop_end:".to_owned(),
            "  %is_nl = icmp eq i32 %ch, 10".to_owned(),
            "  %is_cr = icmp eq i32 %ch, 13".to_owned(),
            "  %is_minus = icmp eq i32 %ch, 45".to_owned(),
            "  %ge48 = icmp sge i32 %ch, 48".to_owned(),
            "  %le57 = icmp sle i32 %ch, 57".to_owned(),
            "  %is_digit = and i1 %ge48, %le57".to_owned(),
            "  %unseen = icmp eq i32 %seen, 0".to_owned(),
            "  %allow_minus = and i1 %is_minus, %unseen".to_owned(),
            "  %neg_next = select i1 %allow_minus, i32 1, i32 %neg".to_owned(),
            "  %digit_i = zext i1 %is_digit to i32".to_owned(),
            "  %d0 = sub i32 %ch, 48".to_owned(),
            "  %d32 = select i1 %is_digit, i32 %d0, i32 0".to_owned(),
            "  %d = sext i32 %d32 to i64".to_owned(),
            "  %mul = mul i64 %acc, 10".to_owned(),
            "  %add = add i64 %mul, %d".to_owned(),
            "  %acc_next = select i1 %is_digit, i64 %add, i64 %acc".to_owned(),
            "  %seen_next = or i32 %seen, %digit_i".to_owned(),
            "  %stop = or i1 %is_nl, %is_cr".to_owned(),
            "  br i1 %stop, label %done, label %cont".to_owned(),
            "cont:".to_owned(),
            "  %i_next = add i64 %i, 1".to_owned(),
            "  br label %loop".to_owned(),
            "done:".to_owned(),
            "  %has = icmp ne i32 %seen, 0".to_owned(),
            "  %nonzero = select i1 %has, i64 %acc, i64 0".to_owned(),
            "  %is_neg = icmp ne i32 %neg, 0".to_owned(),
            "  %negated = sub i64 0, %nonzero".to_owned(),
            "  %result = select i1 %is_neg, i64 %negated, i64 %nonzero".to_owned(),
            "  ret i64 %result".to_owned(),
        ],
    )
}

fn read_line(module: &mut Module) -> String {
    module.require_extern("bpc_c_getchar", "declare i32 @bpc_c_getchar()");
    module.global_defs.push(
        "@bpc_read_line_buf = internal global [256 x i8] zeroinitializer, align 1".to_owned(),
    );
    let empty = module.intern_string("");
    finish(
        BuiltinFunction::ReadLine,
        vec![
            "entry:".to_owned(),
            "  br label %loop".to_owned(),
            "loop:".to_owned(),
            "  %i = phi i64 [ 0, %entry ], [ %i_next, %put ]".to_owned(),
            "  %ch = call i32 @bpc_c_getchar()".to_owned(),
            "  %is_eof = icmp eq i32 %ch, -1".to_owned(),
            "  br i1 %is_eof, label %finish, label %got".to_owned(),
            "got:".to_owned(),
            "  %is_nl = icmp eq i32 %ch, 10".to_owned(),
            "  br i1 %is_nl, label %finish, label %check_limit".to_owned(),
            "check_limit:".to_owned(),
            "  %full = icmp sge i64 %i, 255".to_owned(),
            "  br i1 %full, label %finish, label %check_cr".to_owned(),
            "check_cr:".to_owned(),
            "  %is_cr = icmp eq i32 %ch, 13".to_owned(),
            "  br i1 %is_cr, label %finish, label %put".to_owned(),
            "put:".to_owned(),
            "  %byte = trunc i32 %ch to i8".to_owned(),
            "  %ptr = getelementptr [256 x i8], ptr @bpc_read_line_buf, i64 0, i64 %i".to_owned(),
            "  store i8 %byte, ptr %ptr, align 1".to_owned(),
            "  %i_next = add i64 %i, 1".to_owned(),
            "  br label %loop".to_owned(),
            "finish:".to_owned(),
            "  %endp = getelementptr [256 x i8], ptr @bpc_read_line_buf, i64 0, i64 %i".to_owned(),
            "  store i8 0, ptr %endp, align 1".to_owned(),
            "  %has = icmp sgt i64 %i, 0".to_owned(),
            format!("  %res = select i1 %has, ptr @bpc_read_line_buf, ptr {empty}"),
            "  ret ptr %res".to_owned(),
        ],
    )
}

fn assert(module: &mut Module) -> String {
    module.require_extern("bpc_c_abort", "declare void @bpc_c_abort() noreturn");
    finish(
        BuiltinFunction::Assert,
        vec![
            "entry:".to_owned(),
            "  %failed = icmp eq i64 %a0, 0".to_owned(),
            "  br i1 %failed, label %fail, label %ok".to_owned(),
            "fail:".to_owned(),
            "  call void @bpc_c_abort()".to_owned(),
            "  unreachable".to_owned(),
            "ok:".to_owned(),
            "  ret i64 0".to_owned(),
        ],
    )
}
