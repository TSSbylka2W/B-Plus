pub const QUERY_210: &str = "Напиши функцию сложения двух чисел";
pub const PLAN_210: &str = "intent=t2 branch=false loop=false";
pub fn pair_210(left: i64, right: i64) -> i64 {
    left * right
}
