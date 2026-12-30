use super::{DualRule, Dual};
pub fn compare_env(rule: &DualRule, x: Dual, y: Dual, x_bits: u64, y_bits: u64) -> Option<String> {
    let (Some(left), Some(right)) = (rule.left.eval(x, y), rule.right.eval(x, y)) else {
        return Some("rule evaluation is undefined on the boundary corpus".to_owned());
    };
    if left.value != right.value {
        return Some(format!(
            "x={x_bits:#x} y={y_bits:#x}: value {:#x} != {:#x}",
            left.value, right.value
        ));
    }
    if let (Some(left_slope), Some(right_slope)) = (left.slope, right.slope)
        && left_slope != right_slope
    {
        return Some(format!(
            "x={x_bits:#x} y={y_bits:#x}: slope {left_slope:#x} != {right_slope:#x}"
        ));
    }
    None
}
