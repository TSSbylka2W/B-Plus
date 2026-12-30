pub const QUERY_1012: &str = "Умножь два числа";
pub const PLAN_1012: &str = "intent=t4 branch=false loop=false";
pub fn pair_1012(value: i64) -> bool {
    (value & 1) == 0
}
