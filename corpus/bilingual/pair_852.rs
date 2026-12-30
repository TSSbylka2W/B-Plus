pub const QUERY_852: &str = "Умножь два числа";
pub const PLAN_852: &str = "intent=t4 branch=false loop=false";
pub fn pair_852(value: i64) -> bool {
    (value & 1) == 0
}
