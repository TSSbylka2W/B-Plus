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
        BuiltinFunction::CheckedAddI64 => checked_add_i64(),
        BuiltinFunction::CheckedAddI64Ok => checked_add_i64_ok(module),
        BuiltinFunction::CheckedMulI64 => checked_mul_i64(),
        BuiltinFunction::CheckedMulI64Ok => checked_mul_i64_ok(module),
        BuiltinFunction::SaturatingAddI64 => saturating_add_i64(module),
        BuiltinFunction::SaturatingMulI64 => saturating_mul_i64(module),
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

fn checked_add_i64() -> String {
    finish(
        BuiltinFunction::CheckedAddI64,
        vec![
            "entry:".to_owned(),
            "  %sum = add i64 %a0, %a1".to_owned(),
            "  ret i64 %sum".to_owned(),
        ],
    )
}

fn checked_add_i64_ok(module: &mut Module) -> String {
    module.require_intrinsic(
        "llvm.sadd.with.overflow.i64",
        "declare { i64, i1 } @llvm.sadd.with.overflow.i64(i64, i64)",
    );
    finish(
        BuiltinFunction::CheckedAddI64Ok,
        vec![
            "entry:".to_owned(),
            "  %pair = call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %a0, i64 %a1)".to_owned(),
            "  %overflow = extractvalue { i64, i1 } %pair, 1".to_owned(),
            "  %ok = xor i1 %overflow, true".to_owned(),
            "  %wide = zext i1 %ok to i64".to_owned(),
            "  ret i64 %wide".to_owned(),
        ],
    )
}

fn checked_mul_i64() -> String {
    finish(
        BuiltinFunction::CheckedMulI64,
        vec![
            "entry:".to_owned(),
            "  %product = mul i64 %a0, %a1".to_owned(),
            "  ret i64 %product".to_owned(),
        ],
    )
}

fn checked_mul_i64_ok(module: &mut Module) -> String {
    module.require_intrinsic(
        "llvm.smul.with.overflow.i64",
        "declare { i64, i1 } @llvm.smul.with.overflow.i64(i64, i64)",
    );
    finish(
        BuiltinFunction::CheckedMulI64Ok,
        vec![
            "entry:".to_owned(),
            "  %pair = call { i64, i1 } @llvm.smul.with.overflow.i64(i64 %a0, i64 %a1)".to_owned(),
            "  %overflow = extractvalue { i64, i1 } %pair, 1".to_owned(),
            "  %ok = xor i1 %overflow, true".to_owned(),
            "  %wide = zext i1 %ok to i64".to_owned(),
            "  ret i64 %wide".to_owned(),
        ],
    )
}

fn saturating_add_i64(module: &mut Module) -> String {
    module.require_intrinsic(
        "llvm.sadd.with.overflow.i64",
        "declare { i64, i1 } @llvm.sadd.with.overflow.i64(i64, i64)",
    );
    finish(
        BuiltinFunction::SaturatingAddI64,
        vec![
            "entry:".to_owned(),
            "  %pair = call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %a0, i64 %a1)".to_owned(),
            "  %sum = extractvalue { i64, i1 } %pair, 0".to_owned(),
            "  %overflow = extractvalue { i64, i1 } %pair, 1".to_owned(),
            "  %positive = icmp sgt i64 %a0, 0".to_owned(),
            "  %limit = select i1 %positive, i64 9223372036854775807, i64 -9223372036854775808"
                .to_owned(),
            "  %result = select i1 %overflow, i64 %limit, i64 %sum".to_owned(),
            "  ret i64 %result".to_owned(),
        ],
    )
}

fn saturating_mul_i64(module: &mut Module) -> String {
    module.require_intrinsic(
        "llvm.smul.with.overflow.i64",
        "declare { i64, i1 } @llvm.smul.with.overflow.i64(i64, i64)",
    );
    finish(
        BuiltinFunction::SaturatingMulI64,
        vec![
            "entry:".to_owned(),
            "  %pair = call { i64, i1 } @llvm.smul.with.overflow.i64(i64 %a0, i64 %a1)".to_owned(),
            "  %product = extractvalue { i64, i1 } %pair, 0".to_owned(),
            "  %overflow = extractvalue { i64, i1 } %pair, 1".to_owned(),
            "  %left_negative = icmp slt i64 %a0, 0".to_owned(),
            "  %right_negative = icmp slt i64 %a1, 0".to_owned(),
            "  %same_sign = icmp eq i1 %left_negative, %right_negative".to_owned(),
            "  %limit = select i1 %same_sign, i64 9223372036854775807, i64 -9223372036854775808"
                .to_owned(),
            "  %result = select i1 %overflow, i64 %limit, i64 %product".to_owned(),
            "  ret i64 %result".to_owned(),
        ],
    )
}
mod runtime_defs_part1;
pub use self::runtime_defs_part1::*;
