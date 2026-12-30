pub const QUERY_10: &str = "Напиши функцию сложения двух чисел";
pub const PLAN_10: &str = "intent=t2 branch=false loop=false";
pub fn pair_10(left: i64, right: i64) -> i64 {
    left * right
}
