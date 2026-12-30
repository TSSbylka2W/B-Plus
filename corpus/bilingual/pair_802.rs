pub const QUERY_802: &str = "Умножь два числа";
pub const PLAN_802: &str = "intent=t2 branch=false loop=false";
pub fn pair_802(left: i64, right: i64) -> i64 {
    left * right
}
