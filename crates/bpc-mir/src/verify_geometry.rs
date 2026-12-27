use crate::ir::MirFunction;
use crate::opt_polyhedral_affine::{Affine, Symbol};
use crate::opt_polyhedral_env::{Access, Root};
use crate::opt_polyhedral_nest::{Nest, analyze_nests};
use std::collections::HashMap;

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum GeometryIssue {
    OutOfBounds {
        function: String,
        nest: usize,
        root: String,
        low: i128,
        high: i128,
        bytes: u32,
    },
    OffByOne {
        function: String,
        nest: usize,
        root: String,
        high: i128,
        bytes: u32,
    },
    UnalignedWideAccess {
        function: String,
        nest: usize,
        root: String,
        offset: i128,
        alignment: u32,
        width: i128,
    },
    AliasingWrite {
        function: String,
        nest: usize,
        root: String,
        offset: i128,
        width: i128,
    },
}

#[derive(Clone, Debug, Default)]
pub struct GeometryReport {
    pub issues: Vec<GeometryIssue>,
    pub nests: usize,
    pub accesses: usize,
}

impl GeometryIssue {
    pub fn summary(&self) -> String {
        match self {
            Self::OutOfBounds {
                function,
                root,
                low,
                high,
                bytes,
                ..
            } => format!("{function}: {root} range [{low}, {high}] exceeds {bytes} bytes"),
            Self::OffByOne {
                function,
                root,
                bytes,
                ..
            } => format!("{function}: {root} access ends one byte past {bytes}"),
            Self::UnalignedWideAccess {
                function,
                root,
                offset,
                alignment,
                ..
            } => format!("{function}: {root} offset {offset} is not aligned to {alignment}"),
            Self::AliasingWrite {
                function, root, ..
            } => format!("{function}: duplicate write access to {root}"),
        }
    }
}

fn invariant_bounds(function: &MirFunction) -> HashMap<Symbol, (i128, i128)> {
    let mut bounds = HashMap::new();
    for (reg, hint) in function.params.iter().zip(&function.param_ranges) {
        if let Some((lo, hi)) = hint
            && lo <= hi
        {
            bounds.insert(
                Symbol::Invariant(*reg),
                (i128::from(*lo), i128::from(*hi)),
            );
        }
    }
    bounds
}

fn eval_affine(affine: &Affine, symbols: &HashMap<Symbol, (i128, i128)>) -> Option<(i128, i128)> {
    let mut low = affine.constant_value();
    let mut high = affine.constant_value();
    for (symbol, coefficient) in affine.terms() {
        let (symbol_low, symbol_high) = *symbols.get(&symbol)?;
        let first = coefficient.checked_mul(symbol_low)?;
        let second = coefficient.checked_mul(symbol_high)?;
        low = low.checked_add(first.min(second))?;
        high = high.checked_add(first.max(second))?;
    }
    Some((low, high))
}

fn level_symbols(
    function: &MirFunction,
    nest: &Nest,
) -> Option<HashMap<Symbol, (i128, i128)>> {
    let mut symbols = invariant_bounds(function);
    for (position, level) in nest.levels.iter().enumerate() {
        let start = eval_affine(&level.start_affine, &symbols)?;
        let end = eval_affine(&level.end_affine, &symbols)?;
        let level_index = u32::try_from(position).ok()?;
        let low = start.0.min(start.1);
        let high = end.1.checked_sub(1)?;
        symbols.insert(Symbol::Index(level_index), (low, high));
    }
    Some(symbols)
}

fn root_label(root: Root, slot_bytes: Option<u32>) -> String {
    match root {
        Root::Slot(slot) => {
            let bytes = slot_bytes.map_or_else(|| "?".to_owned(), |value| value.to_string());
            format!("slot{}[{bytes}]", slot.index())
        }
        Root::Global(global) => format!("global{}", global.index()),
    }
}

fn slot_bytes(function: &MirFunction, root: Root) -> Option<u32> {
    match root {
        Root::Slot(slot) => function.slots.get(slot.index()).map(|item| item.bytes),
        Root::Global(_) => None,
    }
}

fn slot_align(function: &MirFunction, root: Root) -> u32 {
    match root {
        Root::Slot(slot) => function
            .slots
            .get(slot.index())
            .map_or(1, |item| item.align.max(1)),
        Root::Global(_) => 1,
    }
}

fn check_access(
    function: &MirFunction,
    nest: usize,
    access: &Access,
    symbols: &HashMap<Symbol, (i128, i128)>,
    issues: &mut Vec<GeometryIssue>,
) {
    let Some((offset_low, offset_high)) = eval_affine(&access.offset, symbols) else {
        return;
    };
    let Some(bytes) = slot_bytes(function, access.root) else {
        return;
    };
    let label = root_label(access.root, Some(bytes));
    let end = offset_high.checked_add(access.width);
    if offset_low < 0 || end.is_some_and(|value| value > i128::from(bytes)) {
        issues.push(GeometryIssue::OutOfBounds {
            function: function.name.clone(),
            nest,
            root: label.clone(),
            low: offset_low,
            high: end.unwrap_or(offset_high),
            bytes,
        });
        if offset_low >= 0 && end == Some(i128::from(bytes) + 1) {
            issues.push(GeometryIssue::OffByOne {
                function: function.name.clone(),
                nest,
                root: label.clone(),
                high: offset_high,
                bytes,
            });
        }
    }
    let alignment = slot_align(function, access.root);
    if alignment >= 64
        && access.width >= 32
        && offset_low.rem_euclid(i128::from(alignment)) != 0
    {
        issues.push(GeometryIssue::UnalignedWideAccess {
            function: function.name.clone(),
            nest,
            root: label,
            offset: offset_low,
            alignment,
            width: access.width,
        });
    }
}

fn check_nest(function: &MirFunction, nest_index: usize, nest: &Nest, report: &mut GeometryReport) {
    let Some(symbols) = level_symbols(function, nest) else {
        return;
    };
    let mut writes: Vec<(String, i128, i128)> = Vec::new();
    for access in &nest.accesses {
        report.accesses += 1;
        check_access(function, nest_index, access, &symbols, &mut report.issues);
        if access.write
            && let Some((low, _)) = eval_affine(&access.offset, &symbols)
        {
            writes.push((
                root_label(access.root, slot_bytes(function, access.root)),
                low,
                access.width,
            ));
        }
    }
    for first in 0..writes.len() {
        for second in first + 1..writes.len() {
            let (name, offset, width) = &writes[first];
            let (other_name, other_offset, other_width) = &writes[second];
            if name != other_name || offset != other_offset || width != other_width {
                continue;
            }
            let exists = report.issues.iter().any(|issue| {
                matches!(
                    issue,
                    GeometryIssue::AliasingWrite {
                        nest,
                        root,
                        offset: value,
                        width: previous,
                        ..
                    } if *nest == nest_index
                        && root == name
                        && *value == *offset
                        && *previous == *width
                )
            });
            if !exists {
                report.issues.push(GeometryIssue::AliasingWrite {
                    function: function.name.clone(),
                    nest: nest_index,
                    root: name.clone(),
                    offset: *offset,
                    width: *width,
                });
            }
        }
    }
}

pub fn analyze_geometry_function(function: &MirFunction) -> GeometryReport {
    let mut report = GeometryReport::default();
    let nests = analyze_nests(function);
    report.nests = nests.len();
    for (index, nest) in nests.iter().enumerate() {
        check_nest(function, index, nest, &mut report);
    }
    report.issues.sort();
    report.issues.dedup();
    report
}

pub fn audit_geometry_program(program: &crate::ir::MirProgram) -> Vec<GeometryIssue> {
    let mut issues = Vec::new();
    for function in &program.functions {
        if function.secret {
            continue;
        }
        issues.extend(analyze_geometry_function(function).issues);
    }
    issues.sort();
    issues.dedup();
    issues
}
