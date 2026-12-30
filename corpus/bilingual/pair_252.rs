pub const QUERY_252: &str = "Умножь два числа";
pub const PLAN_252: &str = "intent=t4 branch=false loop=false";
pub fn pair_252(value: i64) -> bool {
    (value & 1) == 0
}
