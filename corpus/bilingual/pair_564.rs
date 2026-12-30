pub const QUERY_564: &str = "Проверь чётность числа";
pub const PLAN_564: &str = "intent=t4 branch=false loop=false";
pub fn pair_564(value: i64) -> bool {
    (value & 1) == 0
}
