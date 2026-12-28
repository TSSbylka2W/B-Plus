#[path = "support/fuzz.rs"]
mod fuzz;

use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

const COURT_CASES: usize = 512;

#[test]
fn differential_court_covers_512_programs_with_shrinking() {
    let next = AtomicUsize::new(0);
    let failures = Mutex::new(Vec::<String>::new());
    let workers = thread::available_parallelism()
        .map_or(4, |value| value.get().min(8));
    let next_ref = &next;
    let failures_ref = &failures;
    thread::scope(|scope| {
        for worker in 0..workers {
            scope.spawn(move || {
                let dir = fuzz::work_dir(worker);
                loop {
                    let index = next_ref.fetch_add(1, Ordering::Relaxed);
                    if index >= COURT_CASES {
                        break;
                    }
                    if let Err(message) =
                        fuzz::run_case(u64::try_from(index).unwrap_or(0), &dir)
                        && let Ok(mut guard) = failures_ref.lock()
                    {
                        guard.push(message);
                    }
                }
                let _ = std::fs::remove_dir_all(&dir);
            });
        }
    });
    let failures = match failures.into_inner() {
        Ok(value) => value,
        Err(poisoned) => poisoned.into_inner(),
    };
    assert!(
        failures.is_empty(),
        "differential court failed {} cases:\n{}",
        failures.len(),
        failures.join("\n---\n")
    );
}

#[test]
fn shrinker_reduces_source_to_required_lines() {
    let source = "a\nb\nc\nd\n";
    let shrunk = fuzz::shrink_source(source, &|candidate| {
        candidate.lines().count() >= 2
    });
    assert_eq!(shrunk.lines().count(), 2);
}
