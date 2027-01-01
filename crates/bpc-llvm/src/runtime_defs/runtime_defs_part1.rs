use super::{BuiltinFunction, Module, finish};
pub fn read_i64(module: &mut Module) -> String {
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

pub fn read_line(module: &mut Module) -> String {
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

pub fn assert(module: &mut Module) -> String {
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
