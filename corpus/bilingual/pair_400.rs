pub const QUERY_400: &str = "Напиши функцию сложения двух чисел";
pub const PLAN_400: &str = "intent=t0 branch=false loop=false";
pub fn pair_400(left: i64, right: i64) -> i64 {
    left + right
}
