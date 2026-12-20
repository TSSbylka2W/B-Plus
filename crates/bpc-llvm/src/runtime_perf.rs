use crate::context::Module;
use crate::runtime_mem::finish;
use bpc_hir::BuiltinFunction;

pub fn monotonic_ms(module: &mut Module) -> String {
    module.require_extern("clock_gettime", "declare i32 @clock_gettime(i32, ptr)");
    finish(
        BuiltinFunction::MonotonicMs,
        vec![
            "entry:".to_owned(),
            "  %ts = alloca [2 x i64]".to_owned(),
            "  %rc = call i32 @clock_gettime(i32 1, ptr %ts)".to_owned(),
            "  %failed = icmp slt i32 %rc, 0".to_owned(),
            "  br i1 %failed, label %fail, label %ok".to_owned(),
            "ok:".to_owned(),
            "  %secp = getelementptr [2 x i64], ptr %ts, i64 0, i64 0".to_owned(),
            "  %nsecp = getelementptr [2 x i64], ptr %ts, i64 0, i64 1".to_owned(),
            "  %sec = load i64, ptr %secp, align 8".to_owned(),
            "  %nsec = load i64, ptr %nsecp, align 8".to_owned(),
            "  %ms = mul i64 %sec, 1000".to_owned(),
            "  %sub = udiv i64 %nsec, 1000000".to_owned(),
            "  %total = add i64 %ms, %sub".to_owned(),
            "  ret i64 %total".to_owned(),
            "fail:".to_owned(),
            "  ret i64 -1".to_owned(),
        ],
    )
}

pub fn mem_checksum32() -> String {
    finish(
        BuiltinFunction::MemChecksum32,
        vec![
            "entry:".to_owned(),
            "  %ptr = inttoptr i64 %a0 to ptr".to_owned(),
            "  %neg = icmp slt i64 %a1, 0".to_owned(),
            "  br i1 %neg, label %fail, label %init".to_owned(),
            "init:".to_owned(),
            "  br label %loop".to_owned(),
            "loop:".to_owned(),
            "  %i = phi i64 [0, %init], [%inext, %body]".to_owned(),
            "  %sum = phi i64 [0, %init], [%sumnext, %body]".to_owned(),
            "  %done = icmp eq i64 %i, %a1".to_owned(),
            "  br i1 %done, label %exit, label %body".to_owned(),
            "body:".to_owned(),
            "  %p = getelementptr i8, ptr %ptr, i64 %i".to_owned(),
            "  %byte = load i8, ptr %p, align 1".to_owned(),
            "  %wide = zext i8 %byte to i64".to_owned(),
            "  %wide32 = and i64 %wide, 4294967295".to_owned(),
            "  %sumnext = add i64 %sum, %wide32".to_owned(),
            "  %low = and i64 %sumnext, 4294967295".to_owned(),
            "  %inext = add i64 %i, 1".to_owned(),
            "  br label %loop".to_owned(),
            "exit:".to_owned(),
            "  %result = and i64 %sum, 4294967295".to_owned(),
            "  ret i64 %result".to_owned(),
            "fail:".to_owned(),
            "  ret i64 -1".to_owned(),
        ],
    )
}

pub fn taint_slice_checked() -> String {
    finish(
        BuiltinFunction::TaintSliceChecked,
        vec![
            "entry:".to_owned(),
            "  %one = icmp slt i64 %a1, 0".to_owned(),
            "  %two = icmp slt i64 %a2, 0".to_owned(),
            "  %three = icmp slt i64 %a3, 0".to_owned(),
            "  %bad1 = or i1 %one, %two".to_owned(),
            "  %bad2 = or i1 %bad1, %three".to_owned(),
            "  br i1 %bad2, label %fail, label %check".to_owned(),
            "check:".to_owned(),
            "  %end = add i64 %a1, %a2".to_owned(),
            "  %overflow = icmp slt i64 %end, %a1".to_owned(),
            "  %past = icmp sgt i64 %end, %a3".to_owned(),
            "  %bad = or i1 %overflow, %past".to_owned(),
            "  br i1 %bad, label %fail, label %ok".to_owned(),
            "ok:".to_owned(),
            "  ret i64 0".to_owned(),
            "fail:".to_owned(),
            "  ret i64 -1".to_owned(),
        ],
    )
}
