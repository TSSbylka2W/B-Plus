pub const QUERY_130: &str = "Напиши функцию сложения двух чисел";
pub const PLAN_130: &str = "intent=t2 branch=false loop=false";
pub fn pair_130(left: i64, right: i64) -> i64 {
    left * right
}
