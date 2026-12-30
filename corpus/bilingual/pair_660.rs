pub const QUERY_660: &str = "Напиши функцию сложения двух чисел";
pub const PLAN_660: &str = "intent=t4 branch=false loop=false";
pub fn pair_660(value: i64) -> bool {
    (value & 1) == 0
}
