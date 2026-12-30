pub const QUERY_170: &str = "Напиши функцию сложения двух чисел";
pub const PLAN_170: &str = "intent=t2 branch=false loop=false";
pub fn pair_170(left: i64, right: i64) -> i64 {
    left * right
}
