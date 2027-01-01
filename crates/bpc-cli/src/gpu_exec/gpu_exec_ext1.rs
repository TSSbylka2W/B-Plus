use super::{
    GpuBatchReport, Instant, Path, SnnCore, build_synapse_batch, cpu_report, elapsed_ms, run_gpu,
};
pub fn run_synapse_batch(core: &SnnCore, root: &Path) -> GpuBatchReport {
    let started = Instant::now();
    let batch = build_synapse_batch(core);
    match run_gpu(&batch, root) {
        Ok(outcome) if outcome.aggregate == batch.expected => GpuBatchReport {
            backend: String::from("gpu-ptx"),
            device: outcome.device,
            target: outcome.target,
            lanes: batch.lanes,
            synapses: batch.synapses,
            aggregate: outcome.aggregate,
            verified: true,
            elapsed_ms: elapsed_ms(started),
            note: String::from("verified"),
        },
        Ok(_) => cpu_report(&batch, "gpu-verification-mismatch", started),
        Err(reason) => cpu_report(&batch, &reason, started),
    }
}
