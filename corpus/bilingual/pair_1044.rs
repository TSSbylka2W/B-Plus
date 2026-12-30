pub const QUERY_1044: &str = "Проверь чётность числа";
pub const PLAN_1044: &str = "intent=t4 branch=false loop=false";
pub fn pair_1044(value: i64) -> bool {
    (value & 1) == 0
}
