pub const QUERY_844: &str = "Проверь чётность числа";
pub const PLAN_844: &str = "intent=t4 branch=false loop=false";
pub fn pair_844(value: i64) -> bool {
    (value & 1) == 0
}
