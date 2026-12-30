pub const QUERY_260: &str = "Напиши функцию сложения двух чисел";
pub const PLAN_260: &str = "intent=t4 branch=false loop=false";
pub fn pair_260(value: i64) -> bool {
    (value & 1) == 0
}
