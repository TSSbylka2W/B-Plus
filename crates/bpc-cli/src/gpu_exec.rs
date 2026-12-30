use crate::pipeline;
use bpc_neuro::parallel_brain::{
    BatchAggregate, SynapseBatch, build_synapse_batch, parallel_cpu_aggregate,
};
use bpc_neuro::snn_core::SnnCore;
use bpc_neuro::synapse_batch::GF_WORDS;
use bpc_rt::nvcuda::{CudaFunction, DeviceBuffer, KernelArgument, NvCuda};
use std::fmt::Write as _;
use std::path::Path;
use std::time::Instant;

const SOURCE_RELATIVE: &str = "std/neuro_7d.bplus";
const LAUNCH_LANES: usize = 64;
const ELEMENT_BYTES: u64 = 8;

#[derive(Clone, Debug, Default)]
pub struct GpuBatchReport {
    pub backend: String,
    pub device: String,
    pub target: String,
    pub lanes: usize,
    pub synapses: usize,
    pub aggregate: BatchAggregate,
    pub verified: bool,
    pub elapsed_ms: f64,
    pub note: String,
}

impl GpuBatchReport {
    pub fn format_line(&self) -> String {
        let mut line = String::new();
        let _ = write!(
            line,
            "gpu-batch: backend={} device={} target={} lanes={} synapses={} verified={} popc={} tropical={} dual_margin={} dual_slope={} gf={:016x} elapsed_ms={:.2} note={}",
            self.backend,
            self.device,
            self.target,
            self.lanes,
            self.synapses,
            self.verified,
            self.aggregate.popc_sum,
            self.aggregate.tropical_sum,
            self.aggregate.dual_margin_sum,
            self.aggregate.dual_slope_sum,
            self.aggregate.gf_checksum,
            self.elapsed_ms,
            self.note
        );
        line
    }
}

struct GpuOutcome {
    aggregate: BatchAggregate,
    device: String,
    target: String,
}

fn elapsed_ms(started: Instant) -> f64 {
    started.elapsed().as_secs_f64() * 1000.0
}

fn encode_i64(values: &[i64]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(values.len().saturating_mul(8));
    for value in values {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes
}

fn encode_u64(values: &[u64]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(values.len().saturating_mul(8));
    for value in values {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes
}

fn decode_i64(bytes: &[u8]) -> Vec<i64> {
    bytes
        .as_chunks::<8>()
        .0
        .iter()
        .map(|word| i64::from_le_bytes(*word))
        .collect()
}

fn decode_u64(bytes: &[u8]) -> Vec<u64> {
    bytes
        .as_chunks::<8>()
        .0
        .iter()
        .map(|word| u64::from_le_bytes(*word))
        .collect()
}

fn upload<'a>(cuda: &'a NvCuda, bytes: &[u8]) -> Result<DeviceBuffer<'a>, String> {
    DeviceBuffer::from_bytes(cuda, bytes).map_err(|error| format!("CUDA upload failed: {error}"))
}

fn read_buffer(buffer: &DeviceBuffer<'_>, lanes: usize) -> Result<Vec<u8>, String> {
    let mut bytes = vec![0_u8; lanes.saturating_mul(8)];
    buffer
        .read(&mut bytes)
        .map_err(|error| format!("CUDA readback failed: {error}"))?;
    Ok(bytes)
}

fn ptr(buffer: &DeviceBuffer<'_>) -> KernelArgument {
    KernelArgument::DevicePtr(buffer.pointer())
}

fn launch_chunks(
    function: &CudaFunction<'_>,
    base: &[KernelArgument],
    units: usize,
    stride: u64,
) -> Result<(), String> {
    let mut start = 0_usize;
    while start < units {
        let count = units.saturating_sub(start).min(LAUNCH_LANES);
        let offset = u64::try_from(start)
            .unwrap_or(0)
            .saturating_mul(stride)
            .saturating_mul(ELEMENT_BYTES);
        let mut arguments = Vec::with_capacity(base.len().saturating_add(1));
        for argument in base {
            match argument {
                KernelArgument::DevicePtr(pointer) => {
                    arguments.push(KernelArgument::DevicePtr(pointer.wrapping_add(offset)));
                }
                other => arguments.push(*other),
            }
        }
        arguments.push(KernelArgument::I64(i64::try_from(count).unwrap_or(0)));
        function
            .launch([1, 1, 1], [1, 1, 1], 0, &arguments)
            .map_err(|error| format!("CUDA launch failed: {error}"))?;
        start = start.saturating_add(count);
    }
    Ok(())
}

fn gpu_aggregate(
    popc: &[i64],
    tropical: &[i64],
    margins: &[i64],
    slopes: &[i64],
    gf: &[u64],
    lanes: usize,
    gf_lanes: usize,
) -> BatchAggregate {
    let mut out = BatchAggregate::default();
    for value in popc.iter().take(lanes) {
        out.popc_sum = out.popc_sum.saturating_add(*value);
    }
    for value in tropical.iter().take(lanes) {
        out.tropical_sum = out.tropical_sum.saturating_add(*value);
    }
    for value in margins.iter().take(lanes) {
        out.dual_margin_sum = out.dual_margin_sum.saturating_add(*value);
    }
    for value in slopes.iter().take(lanes) {
        out.dual_slope_sum = out.dual_slope_sum.saturating_add(*value);
    }
    for value in gf.iter().take(gf_lanes.saturating_mul(GF_WORDS)) {
        out.gf_checksum ^= *value;
    }
    out
}

fn compile_ptx(source: &Path, target: &str) -> Result<String, String> {
    let path = source.to_string_lossy().into_owned();
    let program =
        pipeline::lower_file(&path).map_err(|error| format!("PTX lower failed: {error:?}"))?;
    let options = bpc_backend::ptx::PtxOptions::with_sm(target)
        .map_err(|error| format!("PTX options failed: {error}"))?;
    bpc_backend::ptx::generate(&program, &options)
        .map_err(|error| format!("PTX generation failed: {error}"))
}

fn run_gpu(batch: &SynapseBatch, root: &Path) -> Result<GpuOutcome, String> {
    let cuda = NvCuda::load().map_err(|error| format!("nvcuda unavailable: {error}"))?;
    let device = cuda
        .first_device()
        .map_err(|error| format!("no CUDA device: {error}"))?;
    cuda.activate_device(device.index)
        .map_err(|error| format!("CUDA context failed: {error}"))?;
    let target = format!("sm_{}{}", device.major, device.minor);
    let ptx = compile_ptx(&root.join(SOURCE_RELATIVE), &target)?;
    let module = cuda
        .load_module(&ptx)
        .map_err(|error| format!("CUDA module failed: {error}"))?;
    let popc_fn = module
        .function("neuro_gpu_popc")
        .map_err(|error| format!("kernel lookup failed: {error}"))?;
    let tropical_fn = module
        .function("neuro_tropical_max")
        .map_err(|error| format!("kernel lookup failed: {error}"))?;
    let dual_fn = module
        .function("neuro_dual_margin")
        .map_err(|error| format!("kernel lookup failed: {error}"))?;
    let gf_fn = module
        .function("neuro_gf256_xtime")
        .map_err(|error| format!("kernel lookup failed: {error}"))?;
    let lanes = batch.lanes;
    let gf_lanes = batch.gf_lanes;
    let popc_input = upload(&cuda, &encode_u64(&batch.popc_input))?;
    let tropical_left = upload(&cuda, &encode_i64(&batch.tropical_left))?;
    let tropical_right = upload(&cuda, &encode_i64(&batch.tropical_right))?;
    let dual_potential = upload(&cuda, &encode_i64(&batch.dual_potential))?;
    let dual_threshold = upload(&cuda, &encode_i64(&batch.dual_threshold))?;
    let zeros = vec![0_u8; lanes.saturating_mul(8)];
    let popc_output = upload(&cuda, &zeros)?;
    let tropical_output = upload(&cuda, &zeros)?;
    let margin_output = upload(&cuda, &zeros)?;
    let slope_output = upload(&cuda, &zeros)?;
    let gf_output = upload(&cuda, &zeros)?;
    launch_chunks(&popc_fn, &[ptr(&popc_input), ptr(&popc_output)], lanes, 1)?;
    launch_chunks(
        &tropical_fn,
        &[
            ptr(&tropical_left),
            ptr(&tropical_right),
            ptr(&tropical_output),
        ],
        lanes,
        1,
    )?;
    launch_chunks(
        &dual_fn,
        &[
            ptr(&dual_potential),
            ptr(&dual_threshold),
            ptr(&margin_output),
            ptr(&slope_output),
        ],
        lanes,
        1,
    )?;
    let gf_stride = u64::try_from(GF_WORDS).unwrap_or(4);
    launch_chunks(
        &gf_fn,
        &[ptr(&popc_input), ptr(&gf_output)],
        gf_lanes,
        gf_stride,
    )?;
    cuda.synchronize()
        .map_err(|error| format!("CUDA sync failed: {error}"))?;
    let popc = decode_i64(&read_buffer(&popc_output, lanes)?);
    let tropical = decode_i64(&read_buffer(&tropical_output, lanes)?);
    let margins = decode_i64(&read_buffer(&margin_output, lanes)?);
    let slopes = decode_i64(&read_buffer(&slope_output, lanes)?);
    let gf = decode_u64(&read_buffer(&gf_output, lanes)?);
    let aggregate = gpu_aggregate(&popc, &tropical, &margins, &slopes, &gf, lanes, gf_lanes);
    Ok(GpuOutcome {
        aggregate,
        device: format!("{} compute {}.{}", device.name, device.major, device.minor),
        target,
    })
}

fn cpu_report(batch: &SynapseBatch, note: &str, started: Instant) -> GpuBatchReport {
    let aggregate = parallel_cpu_aggregate(batch);
    GpuBatchReport {
        backend: String::from("cpu-parallel"),
        device: String::from("cpu"),
        target: String::from("thread-scope"),
        lanes: batch.lanes,
        synapses: batch.synapses,
        verified: aggregate == batch.expected,
        aggregate,
        elapsed_ms: elapsed_ms(started),
        note: String::from(note),
    }
}
mod gpu_exec_ext1;
pub use self::gpu_exec_ext1::*;
