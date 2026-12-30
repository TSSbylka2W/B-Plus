pub const QUERY_1052: &str = "Умножь два числа";
pub const PLAN_1052: &str = "intent=t4 branch=false loop=false";
pub fn pair_1052(value: i64) -> bool {
    (value & 1) == 0
}
