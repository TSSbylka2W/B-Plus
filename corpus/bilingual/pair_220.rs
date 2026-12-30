pub const QUERY_220: &str = "Напиши функцию сложения двух чисел";
pub const PLAN_220: &str = "intent=t4 branch=false loop=false";
pub fn pair_220(value: i64) -> bool {
    (value & 1) == 0
}
