pub const QUERY_12: &str = "Умножь два числа";
pub const PLAN_12: &str = "intent=t4 branch=false loop=false";
pub fn pair_12(value: i64) -> bool {
    (value & 1) == 0
}
