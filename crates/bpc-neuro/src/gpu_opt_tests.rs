use crate::gpu_opt_dispatch::{estimate_loop_work, select_loop_device};
use crate::gpu_opt_harness::{cpu_reference, kernel_source, run_verified, verify_output};
use crate::gpu_opt_hemisphere::{GPU_FLAT_LEN, GPU_KNOB_COUNT, GpuKnobs, GpuOptHemisphere};
use crate::gpu_opt_train::TrainTarget;
use crate::gpu_opt_weights::{embedded, embedded_bytes, gpu_weights_path, load_or_seed, save};
use bpc_mir::{
    Loop, MirBlock, MirBlockId, MirConst, MirFunction, MirInstr, MirTerminator, MirVReg,
    MirVRegInfo, TargetDevice,
};
use bpc_typecheck::{IntKind, Ty};

fn sample_function(instruction_count: usize) -> MirFunction {
    let first = instruction_count / 2;
    let second = instruction_count - first;
    let vregs = vec![MirVRegInfo::plain(Ty::Int(IntKind::I64)); instruction_count];
    let block = |offset: usize, count: usize| MirBlock {
        instrs: (0..count)
            .map(|index| MirInstr::Const {
                dest: MirVReg::new(offset + index),
                value: MirConst::Int(u64::try_from(index).unwrap_or(0)),
            })
            .collect(),
        terminator: Some(MirTerminator::Return(Some(MirVReg::new(offset)))),
    };
    MirFunction {
        id: bpc_hir::FunctionId::new(0),
        def: bpc_resolver::DefId::new(0),
        name: "gpu_opt_sample".to_owned(),
        params: Vec::new(),
        param_ranges: Vec::new(),
        param_min_lengths: Vec::new(),
        return_range: None,
        total: false,
        secret: false,
        algebra: bpc_hir::AlgebraMode::None,
        neuro_flags: bpc_hir::NeuroFlags::NONE,
        sret: None,
        return_type: Ty::Int(IntKind::I64),
        vregs,
        slots: Vec::new(),
        blocks: vec![block(0, first), block(first, second)],
        entry: MirBlockId::new(0),
    }
}

fn sample_vector() -> Vec<f32> {
    (0_u16..32)
        .map(|index| f32::from(index) * 0.03125)
        .collect()
}

#[test]
fn flat_length_matches_layout() {
    let hemisphere = GpuOptHemisphere::seeded();
    let flat = hemisphere.flatten();
    assert_eq!(GPU_FLAT_LEN, 152);
    assert_eq!(flat.len(), GPU_FLAT_LEN);
}

#[test]
fn flatten_restore_roundtrip() {
    let mut source = GpuOptHemisphere::seeded();
    let features = sample_vector();
    let decision = source.trace(&features, &[2, 1, 0, 2]);
    source.reward_update(&decision, 900, 0.2);
    source.update_value(&decision, 900, 0.05);
    assert_eq!(source.steps(), 1);
    let flat = source.flatten();
    let mut target = GpuOptHemisphere::seeded();
    assert!(target.restore(&flat));
    assert_eq!(target.flatten(), flat);
    assert!(!target.restore(&flat[..10]));
}

#[test]
fn knobs_map_choice_indices() {
    let knobs = GpuKnobs::from_choices(&[3, 1, 1, 2]);
    assert_eq!(knobs.workgroup_size, 512);
    assert!(knobs.use_shared_mem);
    assert!(knobs.coalesce_soa);
    assert_eq!(knobs.gpu_unroll, 4);
    let default = GpuKnobs::from_choices(&[0, 0, 0, 0]);
    assert_eq!(default.workgroup_size, 64);
    assert!(!default.use_shared_mem);
    assert!(!default.coalesce_soa);
    assert_eq!(default.gpu_unroll, 1);
}

#[test]
fn weights_roundtrip_and_corrupt_fallback() {
    let base = std::env::temp_dir().join(format!("bpc_gpu_opt_{}", std::process::id()));
    let root = base.join("roundtrip");
    let mut hemisphere = GpuOptHemisphere::seeded();
    let decision = hemisphere.trace(&sample_vector(), &[1, 0, 1, 1]);
    hemisphere.reward_update(&decision, 500, 0.1);
    save(&root, &hemisphere);
    let raw = std::fs::read(gpu_weights_path(&root)).unwrap_or_default();
    assert_eq!(raw.get(..4), Some(b"GPUH".as_slice()));
    let loaded = load_or_seed(&root);
    assert_eq!(loaded.flatten(), hemisphere.flatten());
    let corrupt_root = base.join("corrupt");
    let corrupt_path = gpu_weights_path(&corrupt_root);
    if let Some(parent) = corrupt_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(&corrupt_path, b"BAD!.junk");
    let fallback = load_or_seed(&corrupt_root);
    assert_eq!(fallback.flatten(), embedded().flatten());
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn embedded_gpu_asset_is_valid() {
    let bytes = embedded_bytes();
    assert_eq!(bytes.get(..4), Some(b"GPUH".as_slice()));
    assert_eq!(bytes.len(), 4 + GPU_FLAT_LEN * 4);
    assert_eq!(embedded().flatten().len(), GPU_FLAT_LEN);
}

#[test]
fn train_target_parses_cli_values() {
    assert_eq!(TrainTarget::parse("cpu"), Some(TrainTarget::Cpu));
    assert_eq!(TrainTarget::parse("gpu"), Some(TrainTarget::Gpu));
    assert_eq!(TrainTarget::parse("HYBRID"), Some(TrainTarget::Hybrid));
    assert_eq!(TrainTarget::parse("dma"), None);
    assert!(!TrainTarget::Cpu.includes_gpu());
    assert!(TrainTarget::Gpu.includes_gpu());
    assert!(TrainTarget::Hybrid.includes_gpu());
}

#[test]
fn dispatch_routes_cold_loop_to_cpu_and_hot_to_gpu() {
    let function = sample_function(8);
    let item = Loop {
        header: 0,
        nodes: vec![0, 1],
        preheader: None,
    };
    let (work, bytes) = estimate_loop_work(&function, &item, None);
    assert_eq!(work, 512);
    assert_eq!(bytes, 64);
    assert_eq!(
        select_loop_device(&function, &item, None),
        TargetDevice::Cpu
    );
    let hot = [5_000_000_u64, 0];
    assert_eq!(
        select_loop_device(&function, &item, Some(&hot)),
        TargetDevice::Gpu
    );
}

#[test]
fn dispatch_emits_hybrid_split_for_mid_share() {
    let function = sample_function(8);
    let item = Loop {
        header: 0,
        nodes: vec![0, 1],
        preheader: None,
    };
    let mid = [60_000_u64, 0];
    let device = select_loop_device(&function, &item, Some(&mid));
    assert!(
        matches!(device, TargetDevice::HybridSplit { .. }),
        "expected hybrid split, got {device}"
    );
    if let TargetDevice::HybridSplit { gpu_percent } = device {
        assert!((5..=95).contains(&gpu_percent));
    }
}

#[test]
fn shader_source_reflects_knobs() {
    let knobs = GpuKnobs::from_choices(&[2, 1, 1, 2]);
    let source = kernel_source(&knobs);
    assert!(source.contains("@workgroup_size(256)"));
    assert!(source.contains("array<u32, 1024>"));
    assert!(source.contains("workgroupBarrier()"));
    let direct = GpuKnobs::from_choices(&[0, 0, 0, 0]);
    let plain = kernel_source(&direct);
    assert!(plain.contains("let half = n >> 1u;"));
    assert!(!plain.contains("workgroupBarrier()"));
}

#[test]
fn reference_mismatch_reports_semantic_fail() {
    let input: Vec<u32> = (0..64).map(|value| value * 17 + 3).collect();
    let expected = cpu_reference(&input);
    assert!(verify_output(&expected, &expected).is_ok());
    let mut broken = expected.clone();
    broken[7] ^= 0x40;
    let error = verify_output(&expected, &broken).err();
    assert!(error.is_some_and(|value| value.to_string().contains("semantic_fail")));
    let truncated = expected[..32].to_vec();
    let error = verify_output(&expected, &truncated).err();
    assert!(error.is_some_and(|value| value.to_string().contains("semantic_fail")));
}

#[test]
fn gpu_harness_verifies_output_when_adapter_present() {
    let input: Vec<u32> = (0..128).map(|value| value * 3 + 1).collect();
    let knobs = GpuKnobs::from_choices(&[1, 1, 1, 1]);
    assert_eq!(knobs.workgroup_size, 128);
    assert_eq!(GPU_KNOB_COUNT, 4);
    match run_verified(&input, knobs) {
        Ok(result) => {
            eprintln!("gpu harness verified: {:.4} ms", result.elapsed_ms);
            assert_eq!(result.output, cpu_reference(&input));
            assert!(result.elapsed_ms.is_finite());
            assert!(result.elapsed_ms >= 0.0);
        }
        Err(error) => {
            let text = error.to_string();
            eprintln!("gpu harness skipped: {text}");
            assert!(
                text.contains("unavailable") || text.contains("unsupported"),
                "unexpected gpu harness error: {text}"
            );
        }
    }
}
