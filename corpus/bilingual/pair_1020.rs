pub const QUERY_1020: &str = "Напиши функцию сложения двух чисел";
pub const PLAN_1020: &str = "intent=t4 branch=false loop=false";
pub fn pair_1020(value: i64) -> bool {
    (value & 1) == 0
}
