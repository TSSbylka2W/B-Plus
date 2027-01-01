use super::{
    Arc, AtomicU64, CliError, MODEL_ID, PathBuf, Shared, TcpListener,
    handle, load_model, resolve_root, thread, unix_seconds,
};
use std::time::Duration as StdDuration;

const IDLE_POLL_SECONDS: u64 = 15;
const MIND_KEEPALIVE_SECONDS: u64 = 12;
const MIND_IDLE_SECONDS: u64 = 15;

fn keeper_loop(shared: &Shared) {
    loop {
        thread::sleep(StdDuration::from_secs(MIND_KEEPALIVE_SECONDS));
        if shared.idle_seconds() < MIND_IDLE_SECONDS {
            continue;
        }
        if let Some(model) = &shared.model {
            model.idle_tick(unix_seconds().saturating_mul(1000));
        }
    }
}

fn watchdog_loop(shared: &Shared) {
    loop {
        thread::sleep(StdDuration::from_secs(IDLE_POLL_SECONDS));
        if shared.idle_timeout == 0 {
            continue;
        }
        if shared.idle_seconds() >= shared.idle_timeout {
            shared.save_weights();
            eprintln!(
                "neuro serve idle timeout {}s reached, saved {} and exiting",
                shared.idle_timeout,
                shared.brain_path.display()
            );
            std::process::exit(0);
        }
    }
}

pub fn serve(
    host: &str,
    port: u16,
    brain: Option<&str>,
    root: Option<&str>,
    max_new: usize,
    idle_timeout: u64,
) -> Result<(), CliError> {
    let root_path = resolve_root(root);
    let brain_path = brain.map_or_else(
        || bpc_neuro::brain_model::resolve_brain_path(&root_path),
        PathBuf::from,
    );
    let (model, backend) = load_model(&root_path, &brain_path)?;
    let address = format!("{host}:{port}");
    let listener = TcpListener::bind(&address)
        .map_err(|error| CliError::io(format!("cannot bind `{address}`: {error}")))?;
    eprintln!(
        "neuro serve listening http://{address}/v1 model={MODEL_ID} backend={backend} brain={} max_new={max_new} idle_timeout={idle_timeout}",
        brain_path.display()
    );
    let shared = Arc::new(Shared {
        model,
        root: root_path,
        brain_path,
        max_new,
        idle_timeout,
        last_activity: AtomicU64::new(unix_seconds()),
    });
    if idle_timeout > 0 {
        let watcher = Arc::clone(&shared);
        thread::spawn(move || watchdog_loop(&watcher));
    }
    let keeper = Arc::clone(&shared);
    thread::spawn(move || keeper_loop(&keeper));
    for incoming in listener.incoming() {
        match incoming {
            Ok(stream) => {
                let shared = Arc::clone(&shared);
                thread::spawn(move || {
                    let _ = handle(stream, &shared);
                });
            }
            Err(error) => eprintln!("neuro serve accept error: {error}"),
        }
    }
    Ok(())
}
