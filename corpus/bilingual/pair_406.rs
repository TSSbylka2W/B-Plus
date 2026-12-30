pub const QUERY_406: &str = "Найди сумму элементов массива";
pub const PLAN_406: &str = "intent=t6 branch=false loop=true";
pub fn pair_406(values: [i64; 4]) -> i64 {
    let mut total: i64 = 0;
    for index in 0..4 {
        total += values[index];
    }
    total
}
