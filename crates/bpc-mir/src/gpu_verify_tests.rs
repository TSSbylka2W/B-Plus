use crate::opt_stage5_tests::lower_raw;

fn codes(source: &str) -> Vec<String> {
    let program = lower_raw(source);
    match crate::verify_program(&program, "gpu_test.bplus") {
        Ok(()) => Vec::new(),
        Err(error) => error
            .diagnostics()
            .iter()
            .map(|item| item.id().to_owned())
            .collect(),
    }
}

#[test]
fn accepts_barrier_synchronized_shared_exchange() {
    let source = "#[gpu]\nfn shared_demo(output: *i64) {\n\
        let base: i64 = gpu_shared_base()\n\
        let shared_ptr: *i64 = base as *i64\n\
        let thread_index: i64 = gpu_thread_x()\n\
        shared_ptr[thread_index] = thread_index\n\
        gpu_barrier()\n\
        output[thread_index] = shared_ptr[thread_index]\n\
    }";
    assert!(codes(source).is_empty(), "{:?}", codes(source));
}

#[test]
fn rejects_divergent_barrier() {
    let source = "#[gpu]\nfn divergent_barrier(output: *i64) {\n\
        let thread_index: i64 = gpu_thread_x()\n\
        if thread_index == 0 {\n\
            gpu_barrier()\n\
        }\n\
        output[0] = 1\n\
    }";
    let found = codes(source);
    assert!(found.contains(&"E0703".to_owned()), "{found:?}");
}

#[test]
fn rejects_shared_write_write_race() {
    let source = "#[gpu]\nfn shared_race(output: *i64) {\n\
        let base: i64 = gpu_shared_base()\n\
        let shared_ptr: *i64 = base as *i64\n\
        let thread_index: i64 = gpu_thread_x()\n\
        shared_ptr[0] = thread_index\n\
        output[0] = shared_ptr[0]\n\
    }";
    let found = codes(source);
    assert!(found.contains(&"E0704".to_owned()), "{found:?}");
}

#[test]
fn accepts_disjoint_thread_slots_without_barrier() {
    let source = "#[gpu]\nfn private_slots(output: *i64) {\n\
        let base: i64 = gpu_shared_base()\n\
        let shared_ptr: *i64 = base as *i64\n\
        let thread_index: i64 = gpu_thread_x()\n\
        shared_ptr[thread_index] = thread_index\n\
        output[thread_index] = shared_ptr[thread_index]\n\
    }";
    assert!(codes(source).is_empty(), "{:?}", codes(source));
}
