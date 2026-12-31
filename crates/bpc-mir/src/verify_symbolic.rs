use crate::ir::MirFunction;
use crate::smt_bv::{Arena, Bv, Lit};
use crate::smt_cnf::CnfEncoder;
use crate::smt_sat::{SatResult, solve};
use crate::verify_symbolic_exec::execute;
use bpc_typecheck::Ty;

const MAX_GATES: usize = 160_000;
const MAX_VARS: usize = 160_000;
const MAX_CLAUSES: usize = 600_000;
const MAX_CONFLICTS: usize = 250_000;
const SWEEP_WIDTHS: [u32; 2] = [8, 16];

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SymbolicOutcome {
    Proved,
    Counterexample(Vec<u64>),
    Unknown,
}

pub fn prove_equivalent(before: &MirFunction, after: &MirFunction) -> SymbolicOutcome {
    if before.params.len() != after.params.len() || before.params.len() > 2 {
        return SymbolicOutcome::Unknown;
    }
    if prove_with(before, after, 64, true) == Some(SymbolicOutcome::Proved) {
        return SymbolicOutcome::Proved;
    }
    match prove_with(before, after, 64, false) {
        Some(SymbolicOutcome::Proved) => return SymbolicOutcome::Proved,
        Some(SymbolicOutcome::Counterexample(inputs)) => {
            return SymbolicOutcome::Counterexample(inputs);
        }
        _ => {}
    }
    for width in SWEEP_WIDTHS {
        if let Some(SymbolicOutcome::Counterexample(inputs)) =
            prove_with(before, after, width, false)
            && let Some(expanded) = validate_reduced(before, after, &inputs, width)
        {
            return SymbolicOutcome::Counterexample(expanded);
        }
    }
    SymbolicOutcome::Unknown
}

fn prove_with(
    before: &MirFunction,
    after: &MirFunction,
    width: u32,
    abstract_mul: bool,
) -> Option<SymbolicOutcome> {
    let mut arena = Arena::for_width(width);
    arena.set_abstract_mul(abstract_mul);
    let params: Vec<Bv> = (0..before.params.len())
        .map(|_| arena.bv_var())
        .collect();
    let mut guards = Vec::new();
    let before_value = execute(before, &mut arena, &params, &mut guards)?;
    let after_value = execute(after, &mut arena, &params, &mut guards)?;
    if arena.gate_count() > MAX_GATES {
        return Some(SymbolicOutcome::Unknown);
    }
    let mut constraints = param_constraints(&mut arena, before, &params);
    constraints.extend(param_constraints(&mut arena, after, &params));
    constraints.extend(guards);
    let mut difference = Lit::FALSE;
    for index in 0..arena.width() {
        let diff = arena.xor(before_value.bits[index], after_value.bits[index]);
        difference = arena.or(difference, diff);
    }
    if difference == Lit::FALSE {
        return Some(SymbolicOutcome::Proved);
    }
    constraints.push(difference);
    constraints.retain(|lit| *lit != Lit::TRUE);
    if constraints.contains(&Lit::FALSE) {
        return Some(SymbolicOutcome::Proved);
    }
    let encoder = CnfEncoder::from_assertions(&arena, &constraints)?;
    let num_vars = encoder.num_vars();
    let clauses = encoder.clauses();
    if num_vars > MAX_VARS || clauses.len() > MAX_CLAUSES {
        return Some(SymbolicOutcome::Unknown);
    }
    match solve(num_vars, clauses, MAX_CONFLICTS) {
        SatResult::Unsat => Some(SymbolicOutcome::Proved),
        SatResult::Unknown => Some(SymbolicOutcome::Unknown),
        SatResult::Sat(model) => Some(decode_model(&encoder, &params, &model)),
    }
}

pub fn prove_bv_equal(arena: &mut Arena, left: &Bv, right: &Bv) -> SymbolicOutcome {
    let mut difference = Lit::FALSE;
    for index in 0..arena.width() {
        let bit_diff = arena.xor(left.bits[index], right.bits[index]);
        difference = arena.or(difference, bit_diff);
    }
    if difference == Lit::FALSE {
        return SymbolicOutcome::Proved;
    }
    if difference == Lit::TRUE {
        return SymbolicOutcome::Counterexample(Vec::new());
    }
    let Some(encoder) = CnfEncoder::from_assertions(arena, &[difference]) else {
        return SymbolicOutcome::Unknown;
    };
    let num_vars = encoder.num_vars();
    let clauses = encoder.clauses();
    if num_vars > MAX_VARS || clauses.len() > MAX_CLAUSES {
        return SymbolicOutcome::Unknown;
    }
    match solve(num_vars, clauses, MAX_CONFLICTS) {
        SatResult::Unsat => SymbolicOutcome::Proved,
        SatResult::Unknown => SymbolicOutcome::Unknown,
        SatResult::Sat(_) => SymbolicOutcome::Counterexample(Vec::new()),
    }
}

fn decode_model(encoder: &CnfEncoder, params: &[Bv], model: &[bool]) -> SymbolicOutcome {
    let mut inputs = Vec::with_capacity(params.len());
    for param in params {
        let mut value = 0_u64;
        for (index, bit) in param.bits.iter().enumerate() {
            let set = encoder.value(*bit, model).unwrap_or(false);
            if set {
                value |= 1_u64 << index;
            }
        }
        inputs.push(value);
    }
    SymbolicOutcome::Counterexample(inputs)
}

fn param_constraints(arena: &mut Arena, function: &MirFunction, params: &[Bv]) -> Vec<Lit> {
    let mut constraints = Vec::new();
    for (index, param) in function.params.iter().enumerate() {
        let Some(value) = params.get(index) else {
            continue;
        };
        let Some(info) = function.vregs.get(param.index()) else {
            continue;
        };
        match &info.ty {
            Ty::Bool => {
                let zero = arena.bv_const_width(0);
                let one = arena.bv_const_width(1);
                let is_zero = arena.bv_equal(value, &zero);
                let is_one = arena.bv_equal(value, &one);
                constraints.push(arena.or(is_zero, is_one));
            }
            Ty::Int(kind) => {
                if kind.bits() < 64
                    && let Some(casted) = arena.bv_cast(value, &info.ty)
                {
                    let equal = arena.bv_equal(value, &casted);
                    constraints.push(equal);
                }
            }
            _ => {}
        }
        if let Some((lo, hi)) = function.param_ranges.get(index).copied().flatten() {
            let low = arena.bv_const_width(lo.cast_unsigned());
            let high = arena.bv_const_width(hi.cast_unsigned());
            let above = arena.bv_sge(value, &low);
            let below = arena.bv_sle(value, &high);
            constraints.push(arena.and(above, below));
        }
    }
    constraints
}

fn validate_reduced(
    before: &MirFunction,
    after: &MirFunction,
    inputs: &[u64],
    width: u32,
) -> Option<Vec<u64>> {
    if inputs.len() != before.params.len() || inputs.len() != after.params.len() {
        return None;
    }
    let width = usize::try_from(width).ok()?;
    if width == 0 || width >= 64 {
        return None;
    }
    let mask = (1_u64 << width) - 1;
    let sign_bit = 1_u64 << (width - 1);
    let mut expansions: Vec<Vec<u64>> = vec![Vec::new()];
    for value in inputs {
        let zero = value & mask;
        let sign = if zero & sign_bit != 0 {
            zero | !mask
        } else {
            zero
        };
        let mut next = Vec::new();
        for prefix in &expansions {
            let mut first = prefix.clone();
            first.push(zero);
            next.push(first);
            if sign != zero {
                let mut second = prefix.clone();
                second.push(sign);
                next.push(second);
            }
        }
        expansions = next;
    }
    for candidate in expansions {
        if !inputs_allowed(before, &candidate) || !inputs_allowed(after, &candidate) {
            continue;
        }
        let expected = crate::verify_tv::evaluate_concrete(before, &candidate);
        let actual = crate::verify_tv::evaluate_concrete(after, &candidate);
        if let (Some(left), Some(right)) = (expected, actual)
            && left != right
        {
            return Some(candidate);
        }
    }
    None
}

fn inputs_allowed(function: &MirFunction, inputs: &[u64]) -> bool {
    for (index, param) in function.params.iter().enumerate() {
        let Some(value) = inputs.get(index).copied() else {
            return false;
        };
        let Some(info) = function.vregs.get(param.index()) else {
            return false;
        };
        match &info.ty {
            Ty::Bool => {
                if value > 1 {
                    return false;
                }
            }
            Ty::Int(kind) => {
                if kind.bits() < 64 && crate::opt_const::truncate(value, *kind) != value {
                    return false;
                }
            }
            Ty::Any => {}
            _ => return false,
        }
        if let Some((lo, hi)) = function.param_ranges.get(index).copied().flatten() {
            let signed = value.cast_signed();
            if signed < lo || signed > hi {
                return false;
            }
        }
    }
    true
}
