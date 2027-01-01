use crate::gpu_opt_hemisphere::GpuKnobs;
use crate::{NeuroError, Result};
use std::fmt::Write as _;

const HASH_MUL: u32 = 1_664_525;
const HASH_ADD: u32 = 1_013_904_223;
const INDEX_MUL: u32 = 2_654_435_761;

pub struct GpuTimedResult {
    pub output: Vec<u32>,
    pub elapsed_ms: f64,
    pub knobs: GpuKnobs,
}

fn mix(value: u32, index: u32) -> u32 {
    value
        .wrapping_mul(HASH_MUL)
        .wrapping_add(HASH_ADD)
        ^ index.wrapping_mul(INDEX_MUL)
}

pub fn cpu_reference(input: &[u32]) -> Vec<u32> {
    input
        .iter()
        .enumerate()
        .map(|(index, &value)| mix(value, u32::try_from(index).unwrap_or(u32::MAX)))
        .collect()
}

pub fn verify_output(expected: &[u32], actual: &[u32]) -> Result<()> {
    if expected.len() != actual.len() {
        return Err(NeuroError::Model(format!(
            "semantic_fail: gpu output length {} differs from cpu reference {}",
            actual.len(),
            expected.len()
        )));
    }
    for (index, (&want, &got)) in expected.iter().zip(actual.iter()).enumerate() {
        if want != got {
            return Err(NeuroError::Model(format!(
                "semantic_fail: gpu output mismatch at {index}: expected {want} got {got}"
            )));
        }
    }
    Ok(())
}

pub fn accept_measurement(expected: &[u32], actual: &[u32], elapsed_ms: f64) -> Result<f64> {
    verify_output(expected, actual)?;
    if !elapsed_ms.is_finite() || elapsed_ms < 0.0 {
        return Err(NeuroError::Model(format!(
            "gpu timer rejected invalid measurement: {elapsed_ms}"
        )));
    }
    Ok(elapsed_ms)
}

fn validate_input(input: &[u32], knobs: &GpuKnobs) -> Result<()> {
    if input.is_empty() {
        return Err(NeuroError::Model(
            "gpu opt harness requires non-empty input".to_owned(),
        ));
    }
    if !knobs.coalesce_soa && !input.len().is_multiple_of(2) {
        return Err(NeuroError::Model(
            "gpu opt harness requires even input for coalesce_soa=false".to_owned(),
        ));
    }
    Ok(())
}

fn index_expr(knobs: &GpuKnobs, k: usize) -> String {
    if knobs.coalesce_soa {
        format!("lin{k}")
    } else {
        format!("((lin{k} >> 1u) + (lin{k} & 1u) * half)")
    }
}

fn push_shared_pass(source: &mut String, knobs: &GpuKnobs, unroll: usize) {
    for k in 0..unroll {
        let idx = index_expr(knobs, k);
        let _ = writeln!(source, "    if (lin{k} < n) {{");
        let _ = writeln!(source, "        let idx{k} = {idx};");
        let _ = writeln!(
            source,
            "        let val{k} = (input[idx{k}] * 1664525u + 1013904223u) ^ (idx{k} * 2654435761u);"
        );
        let _ = writeln!(
            source,
            "        tile[lid.x * {unroll}u + {k}u] = val{k};"
        );
        source.push_str("    }\n");
    }
    source.push_str("    workgroupBarrier();\n");
    for k in 0..unroll {
        let idx = index_expr(knobs, k);
        let _ = writeln!(source, "    if (lin{k} < n) {{");
        let _ = writeln!(source, "        let idx{k} = {idx};");
        let _ = writeln!(
            source,
            "        output[idx{k}] = tile[lid.x * {unroll}u + {k}u];"
        );
        source.push_str("    }\n");
    }
}

fn push_direct_pass(source: &mut String, knobs: &GpuKnobs, unroll: usize) {
    for k in 0..unroll {
        let idx = index_expr(knobs, k);
        let _ = writeln!(source, "    if (lin{k} < n) {{");
        let _ = writeln!(source, "        let idx{k} = {idx};");
        let _ = writeln!(
            source,
            "        output[idx{k}] = (input[idx{k}] * 1664525u + 1013904223u) ^ (idx{k} * 2654435761u);"
        );
        source.push_str("    }\n");
    }
}

pub fn kernel_source(knobs: &GpuKnobs) -> String {
    let ws = knobs.workgroup_size.max(1);
    let unroll = usize::try_from(knobs.gpu_unroll.max(1)).unwrap_or(1);
    let mut source = String::new();
    source.push_str("@group(0) @binding(0) var<storage, read> input: array<u32>;\n");
    source.push_str("@group(0) @binding(1) var<storage, read_write> output: array<u32>;\n");
    if knobs.use_shared_mem {
        let tile = ws.saturating_mul(knobs.gpu_unroll.max(1));
        let _ = writeln!(source, "var<workgroup> tile: array<u32, {tile}>;");
    }
    let _ = writeln!(source, "@compute @workgroup_size({ws})");
    if knobs.use_shared_mem {
        source.push_str(
            "fn main(@builtin(global_invocation_id) gid: vec3<u32>, @builtin(local_invocation_id) lid: vec3<u32>) {\n",
        );
    } else {
        source.push_str("fn main(@builtin(global_invocation_id) gid: vec3<u32>) {\n");
    }
    source.push_str("    let n = arrayLength(&input);\n");
    if !knobs.coalesce_soa {
        source.push_str("    let half = n >> 1u;\n");
    }
    let _ = writeln!(source, "    let base = gid.x * {unroll}u;");
    for k in 0..unroll {
        let _ = writeln!(source, "    let lin{k} = base + {k}u;");
    }
    if knobs.use_shared_mem {
        push_shared_pass(&mut source, knobs, unroll);
    } else {
        push_direct_pass(&mut source, knobs, unroll);
    }
    source.push_str("}\n");
    source
}

pub fn run_verified(input: &[u32], knobs: GpuKnobs) -> Result<GpuTimedResult> {
    validate_input(input, &knobs)?;
    let expected = cpu_reference(input);
    let (output, elapsed_ms) = crate::gpu_opt_timer::run_kernel(input, &knobs)?;
    let accepted = accept_measurement(&expected, &output, elapsed_ms)?;
    Ok(GpuTimedResult {
        output,
        elapsed_ms: accepted,
        knobs,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gpu_opt_hemisphere::GpuOptHemisphere;

    fn sample_input() -> Vec<u32> {
        (0_u32..64).map(|value| value.wrapping_mul(17).wrapping_add(3)).collect()
    }

    #[test]
    fn cpu_reference_is_stable() {
        let input = sample_input();
        let output = cpu_reference(&input);
        assert_eq!(output.len(), input.len());
        assert_eq!(output[0], mix(input[0], 0));
        assert_eq!(output[63], mix(input[63], 63));
    }

    #[test]
    fn mismatched_buffer_semantic_fail() {
        let expected = cpu_reference(&sample_input());
        let mut actual = expected.clone();
        actual[5] ^= 1;
        let error = verify_output(&expected, &actual).expect_err("mismatch must fail");
        assert!(error.to_string().contains("semantic_fail"));
        let error = accept_measurement(&expected, &actual, 0.25).expect_err("must reject");
        assert!(error.to_string().contains("semantic_fail"));
    }

    #[test]
    fn matched_buffer_accepts_timer() {
        let expected = cpu_reference(&sample_input());
        let accepted = accept_measurement(&expected, &expected, 0.5).expect("matching buffer");
        assert!((accepted - 0.5).abs() < 0.000_001);
    }

    #[test]
    fn odd_input_rejected_for_non_coalesced() {
        let knobs = GpuKnobs::from_choices(&[0, 0, 0, 0]);
        assert!(validate_input(&[1, 2, 3], &knobs).is_err());
        let coalesced = GpuKnobs::from_choices(&[0, 0, 1, 0]);
        assert!(validate_input(&[1, 2, 3], &coalesced).is_ok());
    }

    #[test]
    fn shader_source_embeds_knobs() {
        let hemisphere = GpuOptHemisphere::seeded();
        let decision = hemisphere.trace(&[0.5; 20], &[2, 1, 1, 2]);
        let knobs = decision.knobs();
        assert_eq!(knobs.workgroup_size, 256);
        assert_eq!(knobs.gpu_unroll, 4);
        assert!(knobs.use_shared_mem);
        assert!(knobs.coalesce_soa);
        let source = kernel_source(&knobs);
        assert!(source.contains("@workgroup_size(256)"));
        assert!(source.contains("array<u32, 1024>"));
        assert!(source.contains("workgroupBarrier()"));
    }
}
