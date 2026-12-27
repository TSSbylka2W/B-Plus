use crate::ids::MirVReg;
use crate::ir::{MirFunction, MirInstr, MirProgram};
use crate::opt_polyhedral_affine::Affine;
use crate::opt_polyhedral_env::AffineEnv;
use crate::opt_polyhedral_nest::{Nest, analyze_nests};
use crate::verify_memory_geom::{
    Bounds, CACHE_LINE, Geometry, InvariantRanges, Region, affine_span, alignment_of,
    bounded_levels, invariant_ranges, natural_alignment, root_geometry,
};
use crate::verify_system::{Axis, AxisFinding, AxisReport};
use std::collections::HashMap;

pub fn verify_program(program: &MirProgram) -> AxisReport {
    let mut report = AxisReport::new(
        Axis::Memory,
        0,
        "polyhedral affine footprints and 64-byte cache geometry",
    );
    for function in &program.functions {
        verify_function(program, function, &mut report);
    }
    report
}

fn verify_function(program: &MirProgram, function: &MirFunction, report: &mut AxisReport) {
    let mut normalized = function.clone();
    crate::opt::optimize_function_before_polyhedral(&mut normalized);
    for block in &mut normalized.blocks {
        block
            .instrs
            .retain(|instr| !matches!(instr, MirInstr::BoundsCheck { .. }));
    }
    let invariants = invariant_ranges(&normalized);
    let nests = analyze_nests(&normalized);
    for nest in &nests {
        verify_nest(program, &normalized, nest, &invariants, report);
    }
    let raw_invariants = invariant_ranges(function);
    verify_direct_accesses(program, function, &raw_invariants, report);
}

fn verify_nest(
    program: &MirProgram,
    function: &MirFunction,
    nest: &Nest,
    invariants: &InvariantRanges,
    report: &mut AxisReport,
) {
    let mut regions = Vec::new();
    for access in &nest.accesses {
        report.checked = report.checked.saturating_add(1);
        let Some(levels) = bounded_levels(nest, invariants) else {
            continue;
        };
        let Some(span) = affine_span(&access.offset, &levels, invariants) else {
            continue;
        };
        let Some(geometry) = root_geometry(program, function, access.root) else {
            continue;
        };
        check_bounds(function, nest, &span, access.width, &geometry, report);
        check_alignment(
            function,
            nest,
            &access.offset,
            access.width,
            &geometry,
            report,
        );
        check_cache(
            function,
            nest,
            &span,
            access.width,
            &access.offset,
            &geometry,
            report,
        );
        regions.push(Region {
            root: access.root,
            span,
            width: access.width,
            write: access.write,
        });
    }
    check_aliasing(function, nest, &regions, report);
}

fn nest_block(nest: &Nest) -> Option<usize> {
    nest.levels.first().map(|level| level.body)
}

fn check_bounds(
    function: &MirFunction,
    nest: &Nest,
    span: &Bounds,
    width: i128,
    geometry: &Geometry,
    report: &mut AxisReport,
) {
    if span.min < 0 {
        report.push(AxisFinding::new(
            "V3-NEGATIVE-INDEX",
            &function.name,
            nest_block(nest),
            format!("affine byte offset starts at {} before the base", span.min),
        ));
        return;
    }
    let last = span.max.saturating_add(width).saturating_sub(1);
    if last >= geometry.bytes {
        let overrun = last.saturating_sub(geometry.bytes).saturating_add(1);
        let code = if overrun == 1 {
            "V3-OFF-BY-ONE"
        } else {
            "V3-OOB"
        };
        report.push(AxisFinding::new(
            code,
            &function.name,
            nest_block(nest),
            format!(
                "footprint [{}, {last}] exceeds {} bytes by {overrun}",
                span.min, geometry.bytes
            ),
        ));
    }
}

fn check_alignment(
    function: &MirFunction,
    nest: &Nest,
    offset: &Affine,
    width: i128,
    geometry: &Geometry,
    report: &mut AxisReport,
) {
    let guaranteed = alignment_of(offset, geometry.align);
    let natural = natural_alignment(width);
    if guaranteed < natural {
        report.push(AxisFinding::new(
            "V3-MISALIGNED",
            &function.name,
            nest_block(nest),
            format!("access width {width} needs alignment {natural}, guaranteed only {guaranteed}"),
        ));
    }
}

fn check_cache(
    function: &MirFunction,
    nest: &Nest,
    span: &Bounds,
    width: i128,
    offset: &Affine,
    geometry: &Geometry,
    report: &mut AxisReport,
) {
    let guaranteed = alignment_of(offset, geometry.align);
    let exact_cross = span.min == span.max
        && span.min.div_euclid(CACHE_LINE) != (span.max + width - 1).div_euclid(CACHE_LINE);
    let may_cross = guaranteed < width && width <= CACHE_LINE;
    let union_wide = span.max + width - span.min > CACHE_LINE;
    if exact_cross || may_cross || union_wide {
        report.push(AxisFinding::new(
            "V3-CACHE-SPLIT",
            &function.name,
            nest_block(nest),
            format!(
                "access [{}, {}] can split a 64-byte cache line (guaranteed alignment {guaranteed})",
                span.min,
                span.max + width - 1
            ),
        ));
    }
}

fn overlaps(left: &Region, right: &Region) -> bool {
    left.root == right.root
        && left.span.min < right.span.max + right.width
        && right.span.min < left.span.max + left.width
}

fn same_shape(left: &Region, right: &Region) -> bool {
    left.span.min == right.span.min && left.span.max == right.span.max && left.width == right.width
}

fn check_aliasing(
    function: &MirFunction,
    nest: &Nest,
    regions: &[Region],
    report: &mut AxisReport,
) {
    for (index, left) in regions.iter().enumerate() {
        for right in regions.iter().skip(index + 1) {
            if left.write && right.write && overlaps(left, right) && !same_shape(left, right) {
                report.push(AxisFinding::new(
                    "V3-ALIASING",
                    &function.name,
                    nest_block(nest),
                    format!(
                        "partially overlapping writes [{}, {}] and [{}, {}]",
                        left.span.min,
                        left.span.max + left.width - 1,
                        right.span.min,
                        right.span.max + right.width - 1
                    ),
                ));
                return;
            }
        }
    }
}

fn verify_direct_accesses(
    program: &MirProgram,
    function: &MirFunction,
    invariants: &InvariantRanges,
    report: &mut AxisReport,
) {
    let env = AffineEnv::build(function, &HashMap::new());
    for (block_index, block) in function.blocks.iter().enumerate() {
        for instr in &block.instrs {
            let Some((address, width)) = direct_access(instr) else {
                continue;
            };
            let Some(access) = env.address(address) else {
                continue;
            };
            let Some(span) = affine_span(&access.offset, &[], invariants) else {
                continue;
            };
            let Some(geometry) = root_geometry(program, function, access.root) else {
                continue;
            };
            report.checked = report.checked.saturating_add(1);
            let last = span.max + width - 1;
            if span.min < 0 || last >= geometry.bytes {
                report.push(AxisFinding::new(
                    "V3-OOB",
                    &function.name,
                    Some(block_index),
                    format!(
                        "constant access [{}, {last}] outside {} bytes",
                        span.min, geometry.bytes
                    ),
                ));
            }
        }
    }
}

fn direct_access(instr: &MirInstr) -> Option<(MirVReg, i128)> {
    match instr {
        MirInstr::Load { address, ty, .. } | MirInstr::Store { address, ty, .. } => {
            let width = i128::from(ty.fixed_bytes()?);
            Some((*address, width))
        }
        MirInstr::MemCopy { dest, bytes, .. } => Some((*dest, i128::from(*bytes))),
        MirInstr::Zero { address, bytes } => Some((*address, i128::from(*bytes))),
        _ => None,
    }
}
