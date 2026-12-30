pub const QUERY_1140: &str = "Напиши функцию сложения двух чисел";
pub const PLAN_1140: &str = "intent=t4 branch=false loop=false";
pub fn pair_1140(value: i64) -> bool {
    (value & 1) == 0
}
