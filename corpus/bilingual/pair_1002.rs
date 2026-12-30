pub const QUERY_1002: &str = "Умножь два числа";
pub const PLAN_1002: &str = "intent=t2 branch=false loop=false";
pub fn pair_1002(left: i64, right: i64) -> i64 {
    left * right
}
