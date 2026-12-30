pub const QUERY_1060: &str = "Напиши функцию сложения двух чисел";
pub const PLAN_1060: &str = "intent=t4 branch=false loop=false";
pub fn pair_1060(value: i64) -> bool {
    (value & 1) == 0
}
