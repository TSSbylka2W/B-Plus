pub const QUERY_1124: &str = "Проверь чётность числа";
pub const PLAN_1124: &str = "intent=t4 branch=false loop=false";
pub fn pair_1124(value: i64) -> bool {
    (value & 1) == 0
}
