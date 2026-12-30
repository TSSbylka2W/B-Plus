pub const QUERY_1046: &str = "Найди сумму элементов массива";
pub const PLAN_1046: &str = "intent=t6 branch=false loop=true";
pub fn pair_1046(values: [i64; 4]) -> i64 {
    let mut total: i64 = 0;
    for index in 0..4 {
        total += values[index];
    }
    total
}
