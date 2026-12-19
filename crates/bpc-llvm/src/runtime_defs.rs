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
        BuiltinFunction::MinI64 => min_i64(),
        BuiltinFunction::MaxI64 => max_i64(),
        BuiltinFunction::ReadI64 => read_i64(module),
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

fn require_printf(module: &mut Module) {
    module.require_extern("printf", "declare i32 @printf(ptr, ...)");
}

fn print(module: &mut Module) -> String {
    require_printf(module);
    module.require_extern("strlen", "declare i64 @strlen(ptr)");
    let fmt_s = module.intern_string("%s");
    let fmt_nl = module.intern_string("\n");
    finish(
        BuiltinFunction::Print,
        vec![
            "entry:".to_owned(),
            format!("  %shown = call i32 (ptr, ...) @printf(ptr {fmt_s}, ptr %a0)"),
            "  %len = call i64 @strlen(ptr %a0)".to_owned(),
            "  %empty = icmp eq i64 %len, 0".to_owned(),
            "  br i1 %empty, label %newline, label %check".to_owned(),
            "check:".to_owned(),
            "  %last = sub i64 %len, 1".to_owned(),
            "  %lastp = getelementptr i8, ptr %a0, i64 %last".to_owned(),
            "  %ch = load i8, ptr %lastp, align 1".to_owned(),
            "  %isnl = icmp eq i8 %ch, 10".to_owned(),
            "  br i1 %isnl, label %done, label %newline".to_owned(),
            "newline:".to_owned(),
            format!("  %added = call i32 (ptr, ...) @printf(ptr {fmt_nl})"),
            "  br label %done".to_owned(),
            "done:".to_owned(),
            "  ret i64 0".to_owned(),
        ],
    )
}

fn print_i64(module: &mut Module) -> String {
    require_printf(module);
    let fmt = module.intern_string("%lld\n");
    finish(
        BuiltinFunction::PrintI64,
        vec![
            "entry:".to_owned(),
            format!("  %shown = call i32 (ptr, ...) @printf(ptr {fmt}, i64 %a0)"),
            "  ret i64 0".to_owned(),
        ],
    )
}

fn print_bool(module: &mut Module) -> String {
    require_printf(module);
    let fmt = module.intern_string("%s");
    let yes = module.intern_string("true\n");
    let no = module.intern_string("false\n");
    finish(
        BuiltinFunction::PrintBool,
        vec![
            "entry:".to_owned(),
            "  %flag = icmp ne i64 %a0, 0".to_owned(),
            format!("  %text = select i1 %flag, ptr {yes}, ptr {no}"),
            format!("  %shown = call i32 (ptr, ...) @printf(ptr {fmt}, ptr %text)"),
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
    module.require_extern("strlen", "declare i64 @strlen(ptr)");
    finish(
        BuiltinFunction::Strlen,
        vec![
            "entry:".to_owned(),
            "  %len = call i64 @strlen(ptr %a0)".to_owned(),
            "  ret i64 %len".to_owned(),
        ],
    )
}

fn strcmp(module: &mut Module) -> String {
    module.require_extern("strcmp", "declare i32 @strcmp(ptr, ptr)");
    finish(
        BuiltinFunction::Strcmp,
        vec![
            "entry:".to_owned(),
            "  %raw = call i32 @strcmp(ptr %a0, ptr %a1)".to_owned(),
            "  %neg = icmp slt i32 %raw, 0".to_owned(),
            "  %pos = icmp sgt i32 %raw, 0".to_owned(),
            "  %lo = sext i1 %neg to i64".to_owned(),
            "  %hi = zext i1 %pos to i64".to_owned(),
            "  %cmp = add i64 %lo, %hi".to_owned(),
            "  ret i64 %cmp".to_owned(),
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
    module.require_extern("scanf", "declare i32 @scanf(ptr, ...)");
    let fmt = module.intern_string("%lld");
    finish(
        BuiltinFunction::ReadI64,
        vec![
            "entry:".to_owned(),
            "  %slot = alloca i64, align 8".to_owned(),
            "  store i64 0, ptr %slot, align 8".to_owned(),
            format!("  %count = call i32 (ptr, ...) @scanf(ptr {fmt}, ptr %slot)"),
            "  %ok = icmp eq i32 %count, 1".to_owned(),
            "  %value = load i64, ptr %slot, align 8".to_owned(),
            "  %result = select i1 %ok, i64 %value, i64 0".to_owned(),
            "  ret i64 %result".to_owned(),
        ],
    )
}

fn assert(module: &mut Module) -> String {
    module.require_extern("exit", "declare void @exit(i32)");
    finish(
        BuiltinFunction::Assert,
        vec![
            "entry:".to_owned(),
            "  %failed = icmp eq i64 %a0, 0".to_owned(),
            "  br i1 %failed, label %fail, label %ok".to_owned(),
            "fail:".to_owned(),
            "  call void @exit(i32 1)".to_owned(),
            "  unreachable".to_owned(),
            "ok:".to_owned(),
            "  ret i64 0".to_owned(),
        ],
    )
}
