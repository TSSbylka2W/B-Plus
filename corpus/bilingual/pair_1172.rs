pub const QUERY_1172: &str = "Умножь два числа";
pub const PLAN_1172: &str = "intent=t4 branch=false loop=false";
pub fn pair_1172(value: i64) -> bool {
    (value & 1) == 0
}
