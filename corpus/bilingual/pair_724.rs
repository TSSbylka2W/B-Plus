pub const QUERY_724: &str = "Проверь чётность числа";
pub const PLAN_724: &str = "intent=t4 branch=false loop=false";
pub fn pair_724(value: i64) -> bool {
    (value & 1) == 0
}
