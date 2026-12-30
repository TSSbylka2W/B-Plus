pub const QUERY_600: &str = "Напиши функцию сложения двух чисел";
pub const PLAN_600: &str = "intent=t0 branch=false loop=false";
pub fn pair_600(left: i64, right: i64) -> i64 {
    left + right
}
