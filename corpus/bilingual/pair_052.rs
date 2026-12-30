pub const QUERY_52: &str = "Умножь два числа";
pub const PLAN_52: &str = "intent=t4 branch=false loop=false";
pub fn pair_52(value: i64) -> bool {
    (value & 1) == 0
}
