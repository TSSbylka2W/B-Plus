use crate::emit_with_triple;
use crate::emitter_tests::{ir, lower};

const SYNC_PROBE: &str = "fn main() {\n\
     let p: i64 = mem_alloc(8)\n\
     if p != 0 {\n\
     atomic_add(p, 1)\n\
     atomic_store(p, 3)\n\
     atomic_fence()\n\
     atomic_load(p)\n\
     mutex_lock(p)\n\
     mutex_unlock(p)\n\
     mem_free(p)\n\
     }\n\
     }\n";

const THREAD_PROBE: &str = "fn worker(arg: i64) -> i64 { return arg }\n\
     fn main() {\n\
     let h = thread_spawn(worker, 1)\n\
     print_i64(thread_join(h))\n\
     }\n";

#[test]
fn emits_atomic_and_mutex_intrinsics() {
    let text = ir(SYNC_PROBE);
    assert!(text.contains("atomicrmw add"), "{text}");
    assert!(text.contains("store atomic i64"), "{text}");
    assert!(text.contains("cmpxchg"), "{text}");
    assert!(text.contains("load atomic i64"), "{text}");
    assert!(text.contains("fence seq_cst"), "{text}");
}

#[test]
fn emits_windows_thread_runtime_symbols() {
    let program = lower(THREAD_PROBE);
    let text = match emit_with_triple(&program, "x86_64-pc-windows-gnu") {
        Ok(text) => text,
        Err(error) => panic!("emit failed: {error}"),
    };
    assert!(text.contains("@CreateThread("), "{text}");
    assert!(text.contains("@WaitForSingleObject("), "{text}");
    assert!(text.contains("@CloseHandle("), "{text}");
    assert!(text.contains("@bpc_rt_thread_entry"), "{text}");
}

#[test]
fn emits_linux_thread_runtime_symbols() {
    let program = lower(THREAD_PROBE);
    let text = match emit_with_triple(&program, "x86_64-unknown-linux-gnu") {
        Ok(text) => text,
        Err(error) => panic!("emit failed: {error}"),
    };
    assert!(text.contains("@pthread_create("), "{text}");
    assert!(text.contains("@pthread_join("), "{text}");
    assert!(!text.contains("@CreateThread"), "{text}");
}
