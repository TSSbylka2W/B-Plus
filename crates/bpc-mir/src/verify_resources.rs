use crate::ids::MirVReg;
use crate::ir::{MirFunction, MirInstr, MirProgram};
use crate::opt_hw_model::HwModel;
use crate::opt_loop::find_loops;
use crate::verify_system::{Axis, AxisFinding, AxisReport};
use bpc_hir::{BuiltinFunction, FunctionId};
use bpc_parser::ast::BinaryOp;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct LoopResources {
    pub header: usize,
    pub instructions: usize,
    pub arithmetic_ops: usize,
    pub memory_ops: usize,
    pub vector_ops: usize,
    pub bytes_accessed: i128,
    pub calls: usize,
    pub allocations: usize,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct FunctionResources {
    pub name: String,
    pub loops: Vec<LoopResources>,
    pub total_instructions: usize,
    pub total_allocations: usize,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ProgramResources {
    pub functions: Vec<FunctionResources>,
    pub hot_instructions: usize,
    pub hot_allocations: usize,
}

struct CallIndex {
    callees: HashMap<MirVReg, FunctionId>,
    builtins: HashMap<FunctionId, BuiltinFunction>,
}

impl CallIndex {
    fn build(function: &MirFunction, program: &MirProgram) -> Self {
        let mut callees = HashMap::new();
        for block in &function.blocks {
            for instr in &block.instrs {
                if let MirInstr::FuncAddr { dest, function } = instr {
                    callees.insert(*dest, *function);
                }
            }
        }
        let builtins = program.builtins.iter().copied().collect();
        Self { callees, builtins }
    }

    fn allocation(&self, callee: MirVReg) -> Option<BuiltinFunction> {
        let id = self.callees.get(&callee)?;
        let kind = self.builtins.get(id)?;
        matches!(
            kind,
            BuiltinFunction::MemAlloc
                | BuiltinFunction::MemAllocZeroed
                | BuiltinFunction::ArenaAlloc
        )
        .then_some(*kind)
    }
}

pub fn collect_program_resources(program: &MirProgram) -> ProgramResources {
    let mut result = ProgramResources::default();
    for function in &program.functions {
        let resources = collect_function(function, program);
        result.hot_instructions = result.hot_instructions.saturating_add(
            resources
                .loops
                .iter()
                .map(|item| item.instructions)
                .sum::<usize>(),
        );
        result.hot_allocations = result.hot_allocations.saturating_add(
            resources
                .loops
                .iter()
                .map(|item| item.allocations)
                .sum::<usize>(),
        );
        result.functions.push(resources);
    }
    result
}

fn collect_function(function: &MirFunction, program: &MirProgram) -> FunctionResources {
    let calls = CallIndex::build(function, program);
    let loops = find_loops(function);
    let mut entries = Vec::with_capacity(loops.len());
    let mut all_allocations = 0_usize;
    for item in &loops {
        let entry = collect_loop(function, &item.nodes, &calls);
        all_allocations = all_allocations.saturating_add(entry.allocations);
        entries.push(entry);
    }
    let total_instructions = function.blocks.iter().map(|block| block.instrs.len()).sum();
    FunctionResources {
        name: function.name.clone(),
        loops: entries,
        total_instructions,
        total_allocations: all_allocations,
    }
}

fn collect_loop(function: &MirFunction, nodes: &[usize], calls: &CallIndex) -> LoopResources {
    let mut result = LoopResources {
        header: nodes.iter().copied().min().unwrap_or(0),
        ..LoopResources::default()
    };
    for &node in nodes {
        let Some(block) = function.blocks.get(node) else {
            continue;
        };
        for instr in &block.instrs {
            result.instructions = result.instructions.saturating_add(1);
            classify_instr(instr, calls, &mut result);
        }
    }
    result
}

fn classify_instr(instr: &MirInstr, calls: &CallIndex, result: &mut LoopResources) {
    match instr {
        MirInstr::Binary { .. } | MirInstr::Unary { .. } => {
            result.arithmetic_ops = result.arithmetic_ops.saturating_add(1);
        }
        MirInstr::Load { ty, .. } | MirInstr::Store { ty, .. } => {
            result.memory_ops = result.memory_ops.saturating_add(1);
            result.bytes_accessed = result
                .bytes_accessed
                .saturating_add(i128::from(ty.fixed_bytes().unwrap_or(8)));
        }
        MirInstr::LoadBe { .. } | MirInstr::StoreBe { .. } => {
            result.memory_ops = result.memory_ops.saturating_add(1);
            result.bytes_accessed = result.bytes_accessed.saturating_add(8);
        }
        MirInstr::MemCopy { bytes, .. } => {
            result.memory_ops = result.memory_ops.saturating_add(1);
            result.bytes_accessed = result
                .bytes_accessed
                .saturating_add(i128::from(*bytes).saturating_mul(2));
        }
        MirInstr::Zero { bytes, .. } => {
            result.memory_ops = result.memory_ops.saturating_add(1);
            result.bytes_accessed = result.bytes_accessed.saturating_add(i128::from(*bytes));
        }
        MirInstr::VectorBinary { .. }
        | MirInstr::VectorUnary { .. }
        | MirInstr::VectorCompare { .. }
        | MirInstr::VectorSimd { .. } => {
            result.vector_ops = result.vector_ops.saturating_add(1);
            result.arithmetic_ops = result.arithmetic_ops.saturating_add(1);
        }
        MirInstr::Call { callee, .. } => {
            result.calls = result.calls.saturating_add(1);
            if calls.allocation(*callee).is_some() {
                result.allocations = result.allocations.saturating_add(1);
            }
        }
        _ => {}
    }
}

pub fn verify_program(program: &MirProgram) -> AxisReport {
    let resources = collect_program_resources(program);
    let model = HwModel::detect();
    let mut report = AxisReport::new(Axis::Resources, program.functions.len(), String::new());
    for (function, stats) in program.functions.iter().zip(&resources.functions) {
        report.checked = report.checked.saturating_add(stats.loops.len());
        report_hot_allocations(function, program, &mut report);
    }
    report.summary = format!(
        "hot loop instructions={}, hot allocations={}, simd lanes={}, vregs on-chip model={}",
        resources.hot_instructions, resources.hot_allocations, model.simd_lanes, model.registers
    );
    report
}

fn report_hot_allocations(function: &MirFunction, program: &MirProgram, report: &mut AxisReport) {
    let calls = CallIndex::build(function, program);
    let loops = find_loops(function);
    let mut reported = HashSet::new();
    for item in &loops {
        for &node in &item.nodes {
            let Some(block) = function.blocks.get(node) else {
                continue;
            };
            for instr in &block.instrs {
                let MirInstr::Call { callee, .. } = instr else {
                    continue;
                };
                let Some(kind) = calls.allocation(*callee) else {
                    continue;
                };
                if !reported.insert(node) {
                    continue;
                }
                report.push(AxisFinding::new(
                    "V6-HOT-ALLOC",
                    &function.name,
                    Some(node),
                    format!("allocation builtin {kind:?} is called inside a hot loop"),
                ));
            }
        }
    }
}

pub fn verify_resource_transition(before: &MirProgram, after: &MirProgram) -> AxisReport {
    let old = collect_program_resources(before);
    let new = collect_program_resources(after);
    let mut report = AxisReport::new(
        Axis::Resources,
        before.functions.len(),
        "resource regression check",
    );
    if new.hot_allocations > old.hot_allocations {
        report.push(AxisFinding::new(
            "V6-RESOURCE-REGRESSION",
            "program",
            None,
            format!(
                "hot-loop allocations grew from {} to {}",
                old.hot_allocations, new.hot_allocations
            ),
        ));
    }
    if new.hot_instructions > old.hot_instructions {
        report.push(AxisFinding::new(
            "V6-RESOURCE-REGRESSION",
            "program",
            None,
            format!(
                "hot-loop instruction count grew from {} to {}",
                old.hot_instructions, new.hot_instructions
            ),
        ));
    }
    report
}

fn clamped_f64(value: u128) -> f64 {
    u32::try_from(value).map_or_else(|_| f64::from(u32::MAX), f64::from)
}

pub fn arithmetic_intensity(loop_stats: &LoopResources) -> f64 {
    let bytes = clamped_f64(loop_stats.bytes_accessed.max(1).cast_unsigned());
    let operations = u128::try_from(loop_stats.arithmetic_ops).unwrap_or(u128::MAX);
    clamped_f64(operations) / bytes
}

pub const fn compute_operation_count(op: BinaryOp) -> bool {
    matches!(
        op,
        BinaryOp::Add
            | BinaryOp::Subtract
            | BinaryOp::Multiply
            | BinaryOp::Divide
            | BinaryOp::Remainder
    )
}
