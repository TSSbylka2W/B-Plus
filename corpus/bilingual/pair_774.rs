pub const QUERY_774: &str = "Проверь чётность числа";
pub const PLAN_774: &str = "intent=t6 branch=false loop=true";
pub fn pair_774(values: [i64; 4]) -> i64 {
    let mut total: i64 = 0;
    for index in 0..4 {
        total += values[index];
    }
    total
}
