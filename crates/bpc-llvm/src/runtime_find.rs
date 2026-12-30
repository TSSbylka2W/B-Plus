use crate::context::Module;
use crate::runtime_mem::{finish, prof};
use bpc_hir::BuiltinFunction;

const CTTZ_DECL: &str = "declare i64 @llvm.cttz.i64(i64, i1 immarg)";

pub fn mem_find_pattern(module: &mut Module) -> String {
    module.require_intrinsic("llvm.cttz.i64", CTTZ_DECL);
    let profile = prof(module);
    let mut lines = vec![
        "entry:".to_owned(),
        "  %ptr = getelementptr i8, ptr %a0, i64 0".to_owned(),
        "  %pat = getelementptr i8, ptr %a2, i64 0".to_owned(),
        "  %lenbad = icmp sle i64 %a1, 0".to_owned(),
        "  %patbad = icmp sle i64 %a3, 0".to_owned(),
        "  %toobig = icmp sgt i64 %a3, %a1".to_owned(),
        "  %bad1 = or i1 %lenbad, %patbad".to_owned(),
        "  %bad = or i1 %bad1, %toobig".to_owned(),
        format!("  br i1 %bad, label %notfound, label %init{profile}"),
        "init:".to_owned(),
        "  %limit = sub i64 %a1, %a3".to_owned(),
        "  %first = load i8, ptr %pat, align 1".to_owned(),
        "  %ins = insertelement <32 x i8> poison, i8 %first, i32 0".to_owned(),
        "  %splat = shufflevector <32 x i8> %ins, <32 x i8> poison, <32 x i32> zeroinitializer"
            .to_owned(),
        "  br label %vec_check".to_owned(),
    ];
    lines.extend(vec_scan_lines());
    lines.extend(scalar_lines());
    lines.extend([
        "found:".to_owned(),
        "  ret i64 %candpos".to_owned(),
        "found_s:".to_owned(),
        "  ret i64 %s".to_owned(),
        "notfound:".to_owned(),
        "  ret i64 -1".to_owned(),
    ]);
    finish(BuiltinFunction::MemFindPattern, lines)
}

fn vec_scan_lines() -> Vec<String> {
    vec![
        "vec_check:".to_owned(),
        "  %i = phi i64 [0, %init], [%inext, %vec_next]".to_owned(),
        "  %remaining = sub i64 %a1, %i".to_owned(),
        "  %has32 = icmp sge i64 %remaining, 32".to_owned(),
        "  br i1 %has32, label %vec_load, label %scalar_entry".to_owned(),
        "vec_load:".to_owned(),
        "  %textp = getelementptr i8, ptr %ptr, i64 %i".to_owned(),
        "  %chunk = load <32 x i8>, ptr %textp, align 1".to_owned(),
        "  %eq = icmp eq <32 x i8> %chunk, %splat".to_owned(),
        "  %bits = bitcast <32 x i1> %eq to i32".to_owned(),
        "  %mask0 = zext i32 %bits to i64".to_owned(),
        "  br label %cand".to_owned(),
        "cand:".to_owned(),
        "  %candmask = phi i64 [%mask0, %vec_load], [%nextmask, %cand_next]".to_owned(),
        "  %candempty = icmp eq i64 %candmask, 0".to_owned(),
        "  br i1 %candempty, label %vec_next, label %cand_take".to_owned(),
        "cand_take:".to_owned(),
        "  %offset = call i64 @llvm.cttz.i64(i64 %candmask, i1 true)".to_owned(),
        "  %candpos = add i64 %i, %offset".to_owned(),
        "  %past = icmp sgt i64 %candpos, %limit".to_owned(),
        "  br i1 %past, label %notfound, label %verify_init".to_owned(),
        "verify_init:".to_owned(),
        "  br label %verify".to_owned(),
        "verify:".to_owned(),
        "  %j = phi i64 [0, %verify_init], [%jinc, %verify_cont]".to_owned(),
        "  %jdone = icmp eq i64 %j, %a3".to_owned(),
        "  br i1 %jdone, label %found, label %verify_cmp".to_owned(),
        "verify_cmp:".to_owned(),
        "  %patp = getelementptr i8, ptr %pat, i64 %j".to_owned(),
        "  %pb = load i8, ptr %patp, align 1".to_owned(),
        "  %at = add i64 %candpos, %j".to_owned(),
        "  %textp2 = getelementptr i8, ptr %ptr, i64 %at".to_owned(),
        "  %tb = load i8, ptr %textp2, align 1".to_owned(),
        "  %same = icmp eq i8 %tb, %pb".to_owned(),
        "  br i1 %same, label %verify_cont, label %cand_next".to_owned(),
        "verify_cont:".to_owned(),
        "  %jinc = add i64 %j, 1".to_owned(),
        "  br label %verify".to_owned(),
        "cand_next:".to_owned(),
        "  %dec = sub i64 %candmask, 1".to_owned(),
        "  %nextmask = and i64 %candmask, %dec".to_owned(),
        "  br label %cand".to_owned(),
        "vec_next:".to_owned(),
        "  %inext = add i64 %i, 32".to_owned(),
        "  br label %vec_check".to_owned(),
    ]
}

fn scalar_lines() -> Vec<String> {
    vec![
        "scalar_entry:".to_owned(),
        "  br label %scalar".to_owned(),
        "scalar:".to_owned(),
        "  %s = phi i64 [%i, %scalar_entry], [%sinc, %scalar_next]".to_owned(),
        "  %s_done = icmp sgt i64 %s, %limit".to_owned(),
        "  br i1 %s_done, label %notfound, label %scalar_cmp".to_owned(),
        "scalar_cmp:".to_owned(),
        "  %stext = getelementptr i8, ptr %ptr, i64 %s".to_owned(),
        "  %sb = load i8, ptr %stext, align 1".to_owned(),
        "  %hit = icmp eq i8 %sb, %first".to_owned(),
        "  br i1 %hit, label %scalar_verify_init, label %scalar_next".to_owned(),
        "scalar_verify_init:".to_owned(),
        "  br label %scalar_verify".to_owned(),
        "scalar_verify:".to_owned(),
        "  %k = phi i64 [0, %scalar_verify_init], [%kinc, %scalar_verify_cont]".to_owned(),
        "  %kdone = icmp eq i64 %k, %a3".to_owned(),
        "  br i1 %kdone, label %found_s, label %scalar_verify_cmp".to_owned(),
        "scalar_verify_cmp:".to_owned(),
        "  %spatp = getelementptr i8, ptr %pat, i64 %k".to_owned(),
        "  %spb = load i8, ptr %spatp, align 1".to_owned(),
        "  %sat = add i64 %s, %k".to_owned(),
        "  %stextp2 = getelementptr i8, ptr %ptr, i64 %sat".to_owned(),
        "  %stb = load i8, ptr %stextp2, align 1".to_owned(),
        "  %ssame = icmp eq i8 %stb, %spb".to_owned(),
        "  br i1 %ssame, label %scalar_verify_cont, label %scalar_next".to_owned(),
        "scalar_verify_cont:".to_owned(),
        "  %kinc = add i64 %k, 1".to_owned(),
        "  br label %scalar_verify".to_owned(),
        "scalar_next:".to_owned(),
        "  %sinc = add i64 %s, 1".to_owned(),
        "  br label %scalar".to_owned(),
    ]
}

pub fn str_find_byte(module: &mut Module) -> String {
    module.require_extern(
        "bpc_c_str_find_byte",
        "declare i64 @bpc_c_str_find_byte(ptr, i64, i64)",
    );
    let body = [
        "entry:",
        "  %result = call i64 @bpc_c_str_find_byte(ptr %a0, i64 %a1, i64 %a2)",
        "  ret i64 %result",
    ];
    finish(
        BuiltinFunction::StrFindByte,
        body.into_iter().map(str::to_owned).collect(),
    )
}
