use crate::ir::MirProgram;
use crate::opt_hetero::{Device, DeviceProfile, candidate_devices};
use crate::opt_hetero_plan::{plan_nest, plan_with_devices, trip_estimate};
use crate::opt_hw_model::HwModel;
use crate::opt_polyhedral::build_domain;
use crate::opt_polyhedral_nest::analyze_nests;
use crate::opt_stage5_tests::{function, lower_raw};
use bpc_sys::Topology;

const TWO_D: &str = "fn work(n: i64[0..8]) -> i64 {\n\
    var a: [8][8]i64 = [[1; 8]; 8]\n\
    var b: [8][8]i64 = [[0; 8]; 8]\n\
    for i in 0..n {\n\
        for j in 0..n {\n\
            b[i][j] = a[i][j] * 3 + 1\n\
        }\n\
    }\n\
    return b[7][6] + a[0][0]\n\
    }\n\
    fn main() { print_i64(work(7)) }\n";

const FIXED: &str = "fn work() -> i64 {\n\
    var a: [8][8]i64 = [[1; 8]; 8]\n\
    var b: [8][8]i64 = [[0; 8]; 8]\n\
    for i in 2..6 {\n\
        for j in 3..7 {\n\
            b[i][j] = a[i][j] * 3 + 1\n\
        }\n\
    }\n\
    return b[7][6] + a[0][0]\n\
    }\n\
    fn main() { print_i64(work()) }\n";

fn before_polyhedral(source: &str) -> MirProgram {
    let mut program = lower_raw(source);
    for item in &mut program.functions {
        if !item.secret {
            crate::opt::optimize_function_before_polyhedral(item);
        }
    }
    program
}

#[test]
fn hetero_plan_partitions_constant_trips_across_nodes() {
    let program = before_polyhedral(FIXED);
    let raw = function(&program, "work");
    let nests = analyze_nests(raw);
    let nest = nests.first().expect("nest");
    let domain = build_domain(nest, raw);
    assert_eq!(trip_estimate(nest), Some(16));
    let model = HwModel::detect();
    let topology = Topology {
        processors: 8,
        nodes: vec![2, 6],
    };
    let plan = plan_nest(nest, &domain, &model, &topology).expect("plan");
    assert_eq!(plan.nodes, vec![2, 6]);
    assert_eq!(plan.device, Device::Simd);
    assert_eq!(plan.phases, 4);
    assert!(plan.wavefront);
    assert_ne!(plan.chunks.len(), 0);
    let mut cursor = 0_i64;
    for chunk in &plan.chunks {
        assert_eq!(chunk.start, cursor);
        assert!(chunk.len > 0);
        assert!(chunk.node < topology.nodes.len());
        assert!(chunk.worker < topology.processors);
        cursor = cursor.saturating_add(chunk.len);
    }
    assert_eq!(cursor, 16);
    assert!(plan.chunks.iter().any(|chunk| chunk.node == 0));
    assert!(plan.chunks.iter().any(|chunk| chunk.node == 1));
    assert_eq!(plan.cache.len(), 3);
    assert!(plan.cache[0].bytes <= plan.cache[1].bytes);
    assert!(plan.cache[1].bytes <= plan.cache[2].bytes);
    assert!(plan.vector_width >= 1);
}

#[test]
fn hetero_plan_uses_same_pipeline_for_gpu_profile() {
    let program = before_polyhedral(FIXED);
    let raw = function(&program, "work");
    let nests = analyze_nests(raw);
    let nest = nests.first().expect("nest");
    let domain = build_domain(nest, raw);
    let model = HwModel::detect();
    let topology = Topology::single(8);
    let mut devices = candidate_devices(&model);
    devices.push(DeviceProfile::gpu(64, 4));
    let plan = plan_with_devices(nest, &domain, &model, &topology, &devices).expect("gpu plan");
    assert_eq!(plan.device, Device::Gpu);
    assert_eq!(plan.lanes, 64);
    assert!(plan.chunks.iter().all(|chunk| chunk.node == 0));
    assert_eq!(plan.phases, 4);
}

#[test]
fn hetero_plan_handles_symbolic_trip_counts() {
    let program = before_polyhedral(TWO_D);
    let raw = function(&program, "work");
    let nests = analyze_nests(raw);
    let nest = nests.first().expect("nest");
    let domain = build_domain(nest, raw);
    assert_eq!(trip_estimate(nest), None);
    let model = HwModel::detect();
    let topology = bpc_sys::detect_topology();
    let plan = plan_nest(nest, &domain, &model, &topology).expect("plan");
    assert_ne!(plan.chunks.len(), 0);
    assert!(plan.chunks.iter().all(|chunk| chunk.len > 0));
    assert!(plan.workers >= 1);
    assert!(plan.cost > 0);
}
