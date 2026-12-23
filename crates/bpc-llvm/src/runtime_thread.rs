use crate::context::Module;
use crate::error::LlvmError;
use crate::runtime_mem::finish;
use bpc_hir::BuiltinFunction;

const ALLOC_DECL: &str = "declare ptr @bpc_c_alloc(i64)";
const FREE_DECL: &str = "declare void @bpc_c_free(ptr)";
const WAIT_ADDRESS_DECL: &str = "declare i32 @WaitOnAddress(ptr, ptr, i64, i32)";
const GET_LAST_ERROR_DECL: &str = "declare i32 @GetLastError()";
const WAKE_SINGLE_DECL: &str = "declare void @WakeByAddressSingle(ptr)";
const WAKE_ALL_DECL: &str = "declare void @WakeByAddressAll(ptr)";
const CREATE_THREAD_DECL: &str = "declare ptr @CreateThread(ptr, i64, ptr, ptr, i32, ptr)";
const WAIT_OBJECT_DECL: &str = "declare i32 @WaitForSingleObject(ptr, i32)";
const CLOSE_HANDLE_DECL: &str = "declare i32 @CloseHandle(ptr)";
const SYSCALL_DECL: &str = "declare i64 @syscall(i64, ...)";
const PTHREAD_CREATE_DECL: &str = "declare i32 @pthread_create(ptr, ptr, ptr, ptr)";
const PTHREAD_JOIN_DECL: &str = "declare i32 @pthread_join(i64, ptr)";

pub fn define(kind: BuiltinFunction, module: &mut Module) -> Result<String, LlvmError> {
    let windows = module.is_windows();
    match kind {
        BuiltinFunction::FutexWait => Ok(futex_wait(module, windows)),
        BuiltinFunction::FutexWake => Ok(futex_wake(module, windows)),
        BuiltinFunction::ThreadSpawn => Ok(thread_spawn(module, windows)),
        BuiltinFunction::ThreadJoin => Ok(thread_join(module, windows)),
        _ => Err(LlvmError::new(format!(
            "thread runtime cannot define `{}`",
            kind.name()
        ))),
    }
}

fn lines_of(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| (*item).to_owned()).collect()
}

fn futex_wait(module: &mut Module, windows: bool) -> String {
    let mut body = lines_of(&[
        "entry:",
        "  %null = icmp eq i64 %a0, 0",
        "  br i1 %null, label %invalid, label %check",
        "check:",
        "  %ptr = inttoptr i64 %a0 to ptr",
        "  %word = load atomic i32, ptr %ptr seq_cst, align 4",
        "  %expected32 = trunc i64 %a1 to i32",
        "  %different = icmp ne i32 %word, %expected32",
        "  br i1 %different, label %mismatch, label %classify",
    ]);
    if windows {
        module.require_extern("WaitOnAddress", WAIT_ADDRESS_DECL);
        module.require_extern("GetLastError", GET_LAST_ERROR_DECL);
        body.extend(lines_of(&[
            "classify:",
            "  %unbounded = icmp slt i64 %a2, 0",
            "  br i1 %unbounded, label %ready, label %bounded",
            "bounded:",
            "  %oversized = icmp sgt i64 %a2, 4294967294",
            "  %finite = select i1 %oversized, i64 4294967294, i64 %a2",
            "  br label %ready",
            "ready:",
            "  %millis64 = phi i64 [ 4294967295, %classify ], [ %finite, %bounded ]",
            "  %millis = trunc i64 %millis64 to i32",
            "  %slot = alloca i64, align 8",
            "  store i64 %a1, ptr %slot, align 8",
            "  %ok = call i32 @WaitOnAddress(ptr %ptr, ptr %slot, i64 4, i32 %millis)",
            "  %failed = icmp eq i32 %ok, 0",
            "  br i1 %failed, label %error, label %woken",
            "woken:",
            "  ret i64 0",
            "error:",
            "  %code = call i32 @GetLastError()",
            "  %expired = icmp eq i32 %code, 1460",
            "  br i1 %expired, label %timedout, label %invalid",
        ]));
    } else {
        module.require_extern("syscall", SYSCALL_DECL);
        body.extend(lines_of(&[
            "classify:",
            "  %unbounded = icmp slt i64 %a2, 0",
            "  br i1 %unbounded, label %ready, label %bounded",
            "bounded:",
            "  %immediate = icmp eq i64 %a2, 0",
            "  br i1 %immediate, label %timedout, label %finite",
            "finite:",
            "  %seconds = udiv i64 %a2, 1000",
            "  %millis = urem i64 %a2, 1000",
            "  %nanos = mul i64 %millis, 1000000",
            "  %timespec = alloca [2 x i64], align 8",
            "  %secptr = getelementptr [2 x i64], ptr %timespec, i64 0, i64 0",
            "  %nsecptr = getelementptr [2 x i64], ptr %timespec, i64 0, i64 1",
            "  store i64 %seconds, ptr %secptr, align 8",
            "  store i64 %nanos, ptr %nsecptr, align 8",
            "  br label %ready",
            "ready:",
            "  %timeout = phi ptr [ null, %classify ], [ %timespec, %finite ]",
            "  %expected64 = zext i32 %expected32 to i64",
            "  %first = call i64 (i64, ...) @syscall(i64 202, ptr %ptr, i64 128, i64 %expected64, ptr %timeout, ptr null, i32 0)",
            "  br label %retry",
            "retry:",
            "  %rc = phi i64 [ %first, %ready ], [ %again, %again_block ]",
            "  %interrupted = icmp eq i64 %rc, -4",
            "  br i1 %interrupted, label %again_block, label %done",
            "again_block:",
            "  %again = call i64 (i64, ...) @syscall(i64 202, ptr %ptr, i64 128, i64 %expected64, ptr %timeout, ptr null, i32 0)",
            "  br label %retry",
            "done:",
            "  %woken = icmp eq i64 %rc, 0",
            "  br i1 %woken, label %success, label %failed",
            "success:",
            "  ret i64 0",
            "failed:",
            "  %contended = icmp eq i64 %rc, -11",
            "  br i1 %contended, label %mismatch, label %other",
            "other:",
            "  %expired = icmp eq i64 %rc, -110",
            "  br i1 %expired, label %timedout, label %invalid",
        ]));
    }
    body.extend(lines_of(&[
        "mismatch:",
        "  ret i64 1",
        "timedout:",
        "  ret i64 -1",
        "invalid:",
        "  ret i64 -2",
    ]));
    finish(BuiltinFunction::FutexWait, body)
}

fn futex_wake(module: &mut Module, windows: bool) -> String {
    let mut body = lines_of(&[
        "entry:",
        "  %null = icmp eq i64 %a0, 0",
        "  br i1 %null, label %invalid, label %awake",
        "awake:",
        "  %ptr = inttoptr i64 %a0 to ptr",
    ]);
    if windows {
        module.require_extern("WakeByAddressSingle", WAKE_SINGLE_DECL);
        module.require_extern("WakeByAddressAll", WAKE_ALL_DECL);
        body.extend(lines_of(&[
            "  %single = icmp eq i64 %a1, 1",
            "  br i1 %single, label %one, label %all",
            "one:",
            "  call void @WakeByAddressSingle(ptr %ptr)",
            "  ret i64 0",
            "all:",
            "  call void @WakeByAddressAll(ptr %ptr)",
            "  ret i64 0",
        ]));
    } else {
        module.require_extern("syscall", SYSCALL_DECL);
        body.extend(lines_of(&[
            "  %nonpositive = icmp sle i64 %a1, 0",
            "  %oversized = icmp sgt i64 %a1, 2147483647",
            "  %clamp = or i1 %nonpositive, %oversized",
            "  %count = select i1 %clamp, i64 2147483647, i64 %a1",
            "  %rc = call i64 (i64, ...) @syscall(i64 202, ptr %ptr, i64 129, i64 %count, ptr null, ptr null, i32 0)",
            "  %failed = icmp slt i64 %rc, 0",
            "  br i1 %failed, label %invalid, label %done",
            "done:",
            "  ret i64 0",
        ]));
    }
    body.extend(lines_of(&["invalid:", "  ret i64 -2"]));
    finish(BuiltinFunction::FutexWake, body)
}

fn thunk_text(windows: bool) -> String {
    let (signature, tail) = if windows {
        (
            "define internal i32 @bpc_rt_thread_entry(ptr %ctx) {",
            "  ret i32 0",
        )
    } else {
        (
            "define internal ptr @bpc_rt_thread_entry(ptr %ctx) {",
            "  ret ptr null",
        )
    };
    let lines = vec![
        signature.to_owned(),
        "entry:".to_owned(),
        "  %funcptr = getelementptr i8, ptr %ctx, i64 0".to_owned(),
        "  %func = load i64, ptr %funcptr, align 8".to_owned(),
        "  %argptr = getelementptr i8, ptr %ctx, i64 8".to_owned(),
        "  %arg = load i64, ptr %argptr, align 8".to_owned(),
        "  %target = inttoptr i64 %func to ptr".to_owned(),
        "  %result = call i64 %target(i64 %arg)".to_owned(),
        "  %resultptr = getelementptr i8, ptr %ctx, i64 24".to_owned(),
        "  store i64 %result, ptr %resultptr, align 8".to_owned(),
        tail.to_owned(),
        "}".to_owned(),
    ];
    lines.join("\n")
}

fn thread_spawn(module: &mut Module, windows: bool) -> String {
    module.require_extern("bpc_c_alloc", ALLOC_DECL);
    module.require_extern("bpc_c_free", FREE_DECL);
    let mut lines = vec!["entry:".to_owned()];
    if !windows {
        lines.push("  %slot = alloca i64, align 8".to_owned());
    }
    lines.extend(lines_of(&[
        "  %ctx = call ptr @bpc_c_alloc(i64 32)",
        "  %empty = icmp eq ptr %ctx, null",
        "  br i1 %empty, label %fail, label %fill",
        "fill:",
        "  store i64 %a0, ptr %ctx, align 8",
        "  %argptr = getelementptr i8, ptr %ctx, i64 8",
        "  store i64 %a1, ptr %argptr, align 8",
        "  %resultptr = getelementptr i8, ptr %ctx, i64 24",
        "  store i64 0, ptr %resultptr, align 8",
    ]));
    if windows {
        module.require_extern("CreateThread", CREATE_THREAD_DECL);
        lines.extend(lines_of(&[
            "  %handleptr = getelementptr i8, ptr %ctx, i64 16",
            "  store ptr null, ptr %handleptr, align 8",
            "  %handle = call ptr @CreateThread(ptr null, i64 0, ptr @bpc_rt_thread_entry, ptr %ctx, i32 0, ptr null)",
            "  %started = icmp ne ptr %handle, null",
            "  br i1 %started, label %success, label %release",
            "success:",
            "  store ptr %handle, ptr %handleptr, align 8",
            "  %id = ptrtoint ptr %ctx to i64",
            "  ret i64 %id",
        ]));
    } else {
        module.require_extern("pthread_create", PTHREAD_CREATE_DECL);
        lines.extend(lines_of(&[
            "  %tidptr = getelementptr i8, ptr %ctx, i64 16",
            "  store i64 0, ptr %tidptr, align 8",
            "  store i64 0, ptr %slot, align 8",
            "  %rc = call i32 @pthread_create(ptr %slot, ptr null, ptr @bpc_rt_thread_entry, ptr %ctx)",
            "  %failed = icmp ne i32 %rc, 0",
            "  br i1 %failed, label %release, label %success",
            "success:",
            "  %tid = load i64, ptr %slot, align 8",
            "  store i64 %tid, ptr %tidptr, align 8",
            "  %id = ptrtoint ptr %ctx to i64",
            "  ret i64 %id",
        ]));
    }
    lines.extend(lines_of(&[
        "release:",
        "  call void @bpc_c_free(ptr %ctx)",
        "  br label %fail",
        "fail:",
        "  ret i64 0",
    ]));
    let mut text = finish(BuiltinFunction::ThreadSpawn, lines);
    text.push_str("\n\n");
    text.push_str(&thunk_text(windows));
    text
}

fn thread_join(module: &mut Module, windows: bool) -> String {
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
