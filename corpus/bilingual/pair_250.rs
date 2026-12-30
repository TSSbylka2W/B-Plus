pub const QUERY_250: &str = "Напиши функцию сложения двух чисел";
pub const PLAN_250: &str = "intent=t2 branch=false loop=false";
pub fn pair_250(left: i64, right: i64) -> i64 {
    left * right
}
