pub const QUERY_700: &str = "Напиши функцию сложения двух чисел";
pub const PLAN_700: &str = "intent=t4 branch=false loop=false";
pub fn pair_700(value: i64) -> bool {
    (value & 1) == 0
}
