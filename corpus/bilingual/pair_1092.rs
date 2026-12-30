pub const QUERY_1092: &str = "Умножь два числа";
pub const PLAN_1092: &str = "intent=t4 branch=false loop=false";
pub fn pair_1092(value: i64) -> bool {
    (value & 1) == 0
}
