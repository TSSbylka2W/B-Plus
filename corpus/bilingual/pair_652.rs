pub const QUERY_652: &str = "Умножь два числа";
pub const PLAN_652: &str = "intent=t4 branch=false loop=false";
pub fn pair_652(value: i64) -> bool {
    (value & 1) == 0
}
