pub const QUERY_740: &str = "Напиши функцию сложения двух чисел";
pub const PLAN_740: &str = "intent=t4 branch=false loop=false";
pub fn pair_740(value: i64) -> bool {
    (value & 1) == 0
}
