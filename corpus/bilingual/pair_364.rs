pub const QUERY_364: &str = "Проверь чётность числа";
pub const PLAN_364: &str = "intent=t4 branch=false loop=false";
pub fn pair_364(value: i64) -> bool {
    (value & 1) == 0
}
