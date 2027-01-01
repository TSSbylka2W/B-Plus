use rayon::ThreadPool;
use std::sync::OnceLock;

fn bench_threads() -> usize {
    let fallback = std::thread::available_parallelism()
        .map_or(8, |count| count.get())
        .min(8);
    std::env::var("BPC_BENCH_THREADS")
        .ok()
        .and_then(|value| value.trim().parse::<usize>().ok())
        .map_or(fallback, |value| value.clamp(1, 32))
}

pub fn pool() -> Option<&'static ThreadPool> {
    static POOL: OnceLock<Option<ThreadPool>> = OnceLock::new();
    POOL.get_or_init(|| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(bench_threads())
            .build()
            .ok()
    })
    .as_ref()
}
