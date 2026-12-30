pub const QUERY_572: &str = "Умножь два числа";
pub const PLAN_572: &str = "intent=t4 branch=false loop=false";
pub fn pair_572(value: i64) -> bool {
    (value & 1) == 0
}
