pub const QUERY_972: &str = "Умножь два числа";
pub const PLAN_972: &str = "intent=t4 branch=false loop=false";
pub fn pair_972(value: i64) -> bool {
    (value & 1) == 0
}
