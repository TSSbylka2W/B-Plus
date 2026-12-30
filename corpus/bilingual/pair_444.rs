pub const QUERY_444: &str = "Проверь чётность числа";
pub const PLAN_444: &str = "intent=t4 branch=false loop=false";
pub fn pair_444(value: i64) -> bool {
    (value & 1) == 0
}
