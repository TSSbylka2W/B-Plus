use crate::decoder_guard::parse_contract;
use crate::neuro_agent::AgentTask;
use crate::oracle_tests::rust_call;

const ZERO_ALLOC_MODULE: &str = r#"
#[cfg(test)]
mod __bpc_quality_tests {
    use super::*;
    use std::alloc::{GlobalAlloc, Layout, System};
    use std::sync::atomic::{AtomicUsize, Ordering};
    static __BPC_ALLOCS: AtomicUsize = AtomicUsize::new(0);
    struct __BpcAlloc;
    #[global_allocator]
    static __BPC_GLOBAL_ALLOC: __BpcAlloc = __BpcAlloc;
    unsafe impl GlobalAlloc for __BpcAlloc {
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            __BPC_ALLOCS.fetch_add(1, Ordering::SeqCst);
            unsafe { System.alloc(layout) }
        }
        unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
            unsafe { System.dealloc(ptr, layout) }
        }
    }
    #[test]
    fn oracle_zero_alloc() {
        let before = __BPC_ALLOCS.load(Ordering::SeqCst);
        let _ = __CALL__;
        let after = __BPC_ALLOCS.load(Ordering::SeqCst);
        assert_eq!(before, after, "zero-alloc violated");
    }
}
"#;

pub fn zero_alloc_module(task: &AgentTask) -> Option<String> {
    if !task.quality.zero_alloc {
        return None;
    }
    let contract = parse_contract(&task.signature);
    let name = if contract.name.is_empty() {
        "solution"
    } else {
        contract.name.as_str()
    };
    let call = rust_call(name, &contract, 1)?;
    Some(ZERO_ALLOC_MODULE.replace("__CALL__", &call))
}
