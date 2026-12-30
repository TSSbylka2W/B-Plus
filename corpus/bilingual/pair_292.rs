pub const QUERY_292: &str = "Умножь два числа";
pub const PLAN_292: &str = "intent=t4 branch=false loop=false";
pub fn pair_292(value: i64) -> bool {
    (value & 1) == 0
}
