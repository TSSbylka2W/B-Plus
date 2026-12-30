pub const QUERY_460: &str = "Напиши функцию сложения двух чисел";
pub const PLAN_460: &str = "intent=t4 branch=false loop=false";
pub fn pair_460(value: i64) -> bool {
    (value & 1) == 0
}
