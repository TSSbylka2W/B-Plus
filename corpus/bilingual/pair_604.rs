pub const QUERY_604: &str = "Проверь чётность числа";
pub const PLAN_604: &str = "intent=t4 branch=false loop=false";
pub fn pair_604(value: i64) -> bool {
    (value & 1) == 0
}
