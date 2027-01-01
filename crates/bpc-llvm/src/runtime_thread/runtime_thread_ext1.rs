use super::{
    BuiltinFunction, CLOSE_HANDLE_DECL, FREE_DECL, Module, PTHREAD_JOIN_DECL, WAIT_OBJECT_DECL,
    finish, lines_of,
};
pub fn thread_join(module: &mut Module, windows: bool) -> String {
    module.require_extern("bpc_c_free", FREE_DECL);
    let mut lines = lines_of(&[
        "entry:",
        "  %null = icmp eq i64 %a0, 0",
        "  br i1 %null, label %fail, label %wait",
        "wait:",
        "  %ctx = inttoptr i64 %a0 to ptr",
        "  %handleptr = getelementptr i8, ptr %ctx, i64 16",
    ]);
    if windows {
        module.require_extern("WaitForSingleObject", WAIT_OBJECT_DECL);
        module.require_extern("CloseHandle", CLOSE_HANDLE_DECL);
        lines.extend(lines_of(&[
            "  %handle = load ptr, ptr %handleptr, align 8",
            "  call i32 @WaitForSingleObject(ptr %handle, i32 -1)",
            "  call i32 @CloseHandle(ptr %handle)",
        ]));
    } else {
        module.require_extern("pthread_join", PTHREAD_JOIN_DECL);
        lines.extend(lines_of(&[
            "  %handle = load i64, ptr %handleptr, align 8",
            "  call i32 @pthread_join(i64 %handle, ptr null)",
        ]));
    }
    lines.extend(lines_of(&[
        "  %resultptr = getelementptr i8, ptr %ctx, i64 24",
        "  %result = load i64, ptr %resultptr, align 8",
        "  call void @bpc_c_free(ptr %ctx)",
        "  ret i64 %result",
        "fail:",
        "  ret i64 0",
    ]));
    finish(BuiltinFunction::ThreadJoin, lines)
}
