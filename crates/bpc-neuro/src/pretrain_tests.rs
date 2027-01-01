use crate::pretrain::{build_windows, frequent_tokens, push_unique};
use std::collections::HashMap;

#[test]
fn windows_split_on_unknown_tokens_and_max_len() {
    let encoded = vec![vec![1_u32, 2, 3, 9, 4, 5]];
    let local: HashMap<u32, usize> = [(1_u32, 10_usize), (2, 11), (3, 12), (4, 13), (5, 14)]
        .into_iter()
        .collect();
    let windows = build_windows(&encoded, &local, 3);
    assert_eq!(windows, vec![vec![10, 11, 12], vec![13, 14]]);
}

#[test]
fn frequent_tokens_orders_by_count_and_limit() {
    let encoded = vec![vec![5_u32, 5, 7, 7, 7, 9], vec![9_u32, 5]];
    let top = frequent_tokens(&encoded, 2);
    assert_eq!(top, vec![5, 7]);
}

#[test]
fn push_unique_keeps_order_and_skips_duplicates() {
    let mut tokens = vec![3_u32, 1];
    push_unique(&mut tokens, 1);
    push_unique(&mut tokens, 8);
    assert_eq!(tokens, vec![3, 1, 8]);
}
