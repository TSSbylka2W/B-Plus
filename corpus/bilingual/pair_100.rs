pub const QUERY_100: &str = "Напиши функцию сложения двух чисел";
pub const PLAN_100: &str = "intent=t4 branch=false loop=false";
pub fn pair_100(value: i64) -> bool {
    (value & 1) == 0
}
