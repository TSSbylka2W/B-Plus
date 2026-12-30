pub const QUERY_172: &str = "Умножь два числа";
pub const PLAN_172: &str = "intent=t4 branch=false loop=false";
pub fn pair_172(value: i64) -> bool {
    (value & 1) == 0
}
