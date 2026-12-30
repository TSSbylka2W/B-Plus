pub const QUERY_1132: &str = "Умножь два числа";
pub const PLAN_1132: &str = "intent=t4 branch=false loop=false";
pub fn pair_1132(value: i64) -> bool {
    (value & 1) == 0
}
