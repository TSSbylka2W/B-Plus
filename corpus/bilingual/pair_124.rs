pub const QUERY_124: &str = "Проверь чётность числа";
pub const PLAN_124: &str = "intent=t4 branch=false loop=false";
pub fn pair_124(value: i64) -> bool {
    (value & 1) == 0
}
