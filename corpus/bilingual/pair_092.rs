pub const QUERY_92: &str = "Умножь два числа";
pub const PLAN_92: &str = "intent=t4 branch=false loop=false";
pub fn pair_92(value: i64) -> bool {
    (value & 1) == 0
}
