pub const QUERY_924: &str = "Проверь чётность числа";
pub const PLAN_924: &str = "intent=t4 branch=false loop=false";
pub fn pair_924(value: i64) -> bool {
    (value & 1) == 0
}
