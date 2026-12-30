pub const QUERY_884: &str = "Проверь чётность числа";
pub const PLAN_884: &str = "intent=t4 branch=false loop=false";
pub fn pair_884(value: i64) -> bool {
    (value & 1) == 0
}
