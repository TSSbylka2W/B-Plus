use super::{
    efficiency_reward, estimate_cost, optimization_hits, optimize_source, planned_formulas,
};
use crate::neuro_agent_opt_laws::boundary_equivalence;
use crate::verify_pool_types::Reward;

#[test]
fn rewrites_branch_and_parity_patterns() {
    let source = "fn even(value: i64) -> bool {\n    if value % 2 == 0 {\n        return true\n    }\n    return false\n}\n";
    let (optimized, applied) = optimize_source(source);
    assert!(optimized.contains("value & 1 == 0"));
    assert!(optimized.contains("return value & 1 == 0"));
    assert!(applied.iter().any(|item| item == "branch-to-math"));
    assert!(estimate_cost(&optimized) < estimate_cost(source));
    assert!(
        optimization_hits(source, &optimized)
            .iter()
            .any(|item| item == "opt-branch-to-math")
    );
    assert!(boundary_equivalence(source, &optimized));
}

#[test]
fn efficiency_reward_exceeds_base() {
    let before = "fn f(x: i64) -> bool {\n    if x % 2 == 0 {\n        return true\n    }\n    return false\n}\n";
    let (after, _) = optimize_source(before);
    let reward = efficiency_reward(Reward::passed(), true, Some(before), &after);
    assert!(reward.value_milli > 1000);
    assert!(reward.value_milli <= 2500);
    let unchanged = efficiency_reward(Reward::passed(), false, Some(before), &after);
    assert_eq!(unchanged.value_milli, 1000);
}

#[test]
fn plan_selects_vault_formulas() {
    let context = "L6 Optimization: bit packing and SWAR masks: Pack fields";
    let formulas = planned_formulas(
        "fn f(x: i64) -> bool { if x % 2 == 0 { return true } }",
        context,
    );
    assert!(formulas.iter().any(|id| id.starts_with("opt-")));
}
