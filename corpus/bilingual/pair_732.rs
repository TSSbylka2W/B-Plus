pub const QUERY_732: &str = "Умножь два числа";
pub const PLAN_732: &str = "intent=t4 branch=false loop=false";
pub fn pair_732(value: i64) -> bool {
    (value & 1) == 0
}
