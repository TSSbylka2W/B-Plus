pub const QUERY_492: &str = "Умножь два числа";
pub const PLAN_492: &str = "intent=t4 branch=false loop=false";
pub fn pair_492(value: i64) -> bool {
    (value & 1) == 0
}
