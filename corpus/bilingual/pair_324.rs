pub const QUERY_324: &str = "Проверь чётность числа";
pub const PLAN_324: &str = "intent=t4 branch=false loop=false";
pub fn pair_324(value: i64) -> bool {
    (value & 1) == 0
}
