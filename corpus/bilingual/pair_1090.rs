pub const QUERY_1090: &str = "Напиши функцию сложения двух чисел";
pub const PLAN_1090: &str = "intent=t2 branch=false loop=false";
pub fn pair_1090(left: i64, right: i64) -> i64 {
    left * right
}
