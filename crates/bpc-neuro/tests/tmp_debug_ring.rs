#![allow(dead_code)]

mod bplus;

#[test]
fn debug_ring() {
    let (task, _) = bplus::ring::task(1);
    let root = std::env::temp_dir().join(format!("bpc-dbg-ring-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::create_dir_all(root.join(".bpc"));
    let mut agent = task.clone();
    agent.batch = 4;
    agent.iterations = 1;
    agent.write_target = false;
    let outcome = bpc_neuro::neuro_agent::run_agent_task(&root, &agent);
    match outcome {
        Ok(value) => {
            eprintln!("RING success={} diag_len={} diag={:?} trace={:?}", value.success, value.diagnostics.len(), value.diagnostics, value.trace);
        }
        Err(error) => eprintln!("RING err={error}"),
    }
    let _ = std::fs::remove_dir_all(&root);
}
