pub const QUERY_140: &str = "Напиши функцию сложения двух чисел";
pub const PLAN_140: &str = "intent=t4 branch=false loop=false";
pub fn pair_140(value: i64) -> bool {
    (value & 1) == 0
}
