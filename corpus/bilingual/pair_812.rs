pub const QUERY_812: &str = "Умножь два числа";
pub const PLAN_812: &str = "intent=t4 branch=false loop=false";
pub fn pair_812(value: i64) -> bool {
    (value & 1) == 0
}
