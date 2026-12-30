pub const QUERY_804: &str = "Проверь чётность числа";
pub const PLAN_804: &str = "intent=t4 branch=false loop=false";
pub fn pair_804(value: i64) -> bool {
    (value & 1) == 0
}
