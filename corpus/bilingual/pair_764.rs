pub const QUERY_764: &str = "Проверь чётность числа";
pub const PLAN_764: &str = "intent=t4 branch=false loop=false";
pub fn pair_764(value: i64) -> bool {
    (value & 1) == 0
}
