pub const QUERY_1050: &str = "Напиши функцию сложения двух чисел";
pub const PLAN_1050: &str = "intent=t2 branch=false loop=false";
pub fn pair_1050(left: i64, right: i64) -> i64 {
    left * right
}
