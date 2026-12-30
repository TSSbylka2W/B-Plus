pub const QUERY_892: &str = "Умножь два числа";
pub const PLAN_892: &str = "intent=t4 branch=false loop=false";
pub fn pair_892(value: i64) -> bool {
    (value & 1) == 0
}
