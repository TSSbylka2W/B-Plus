pub const QUERY_1084: &str = "Проверь чётность числа";
pub const PLAN_1084: &str = "intent=t4 branch=false loop=false";
pub fn pair_1084(value: i64) -> bool {
    (value & 1) == 0
}
