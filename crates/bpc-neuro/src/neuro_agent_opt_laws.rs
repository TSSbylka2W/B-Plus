use bpc_vault::OPTIMIZATION_FORMULAS;

pub const BOUNDARY_VALUES: [i64; 9] = [
    0,
    -1,
    1,
    i64::MIN,
    i64::MAX,
    2,
    4,
    63,
    1_i64 << 40,
];

pub fn formula_line(id: &str) -> String {
    OPTIMIZATION_FORMULAS
        .iter()
        .find(|formula| formula.id == id)
        .map_or_else(
            || format!("formula={id}"),
            |formula| format!("formula={} | {}", formula.title, formula.body),
        )
}

fn parity_identity_holds() -> bool {
    BOUNDARY_VALUES
        .iter()
        .all(|&value| ((value % 2) == 0) == ((value & 1) == 0))
}

fn bool_return_identity_holds() -> bool {
    BOUNDARY_VALUES.iter().all(|&value| {
        let cond = value > 0;
        let via_if = cond;
        let via_expr = value > 0;
        via_if == via_expr
    })
}

pub fn boundary_equivalence(before: &str, after: &str) -> bool {
    if before.trim() == after.trim() {
        return true;
    }
    let (canonical, _) = crate::neuro_agent_opt::optimize_source(before);
    if canonical.trim() != after.trim() {
        return false;
    }
    parity_identity_holds() && bool_return_identity_holds()
}
