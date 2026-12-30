pub const QUERY_964: &str = "Проверь чётность числа";
pub const PLAN_964: &str = "intent=t4 branch=false loop=false";
pub fn pair_964(value: i64) -> bool {
    (value & 1) == 0
}
