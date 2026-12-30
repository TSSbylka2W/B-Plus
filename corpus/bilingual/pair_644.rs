pub const QUERY_644: &str = "Проверь чётность числа";
pub const PLAN_644: &str = "intent=t4 branch=false loop=false";
pub fn pair_644(value: i64) -> bool {
    (value & 1) == 0
}
