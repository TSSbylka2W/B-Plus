pub const QUERY_84: &str = "Проверь чётность числа";
pub const PLAN_84: &str = "intent=t4 branch=false loop=false";
pub fn pair_84(value: i64) -> bool {
    (value & 1) == 0
}
