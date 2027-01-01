use std::sync::{Condvar, Mutex, OnceLock};

const DEFAULT_JOBS: usize = 10;

struct Gate {
    active: Mutex<usize>,
    ready: Condvar,
}

fn gate() -> &'static Gate {
    static GATE: OnceLock<Gate> = OnceLock::new();
    GATE.get_or_init(|| Gate {
        active: Mutex::new(0),
        ready: Condvar::new(),
    })
}

fn jobs() -> usize {
    std::env::var("BPC_ORACLE_JOBS")
        .ok()
        .and_then(|value| value.trim().parse::<usize>().ok())
        .unwrap_or(DEFAULT_JOBS)
        .clamp(1, 32)
}

pub struct GateGuard;

impl Drop for GateGuard {
    fn drop(&mut self) {
        let mut active = gate()
            .active
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *active = active.saturating_sub(1);
        drop(active);
        gate().ready.notify_one();
    }
}

pub fn acquire() -> GateGuard {
    let limit = jobs();
    let mut active = gate()
        .active
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    while *active >= limit {
        active = gate()
            .ready
            .wait(active)
            .unwrap_or_else(std::sync::PoisonError::into_inner);
    }
    *active = active.saturating_add(1);
    GateGuard
}
