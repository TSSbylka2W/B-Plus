pub fn compose_three(first_value: i64, second_value: i64, third_value: i64) -> i64 {
    let partial: i64 = first_value + second_value;
    partial + third_value
}
