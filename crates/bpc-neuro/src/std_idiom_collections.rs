use super::push;

pub(super) fn add_slices(out: &mut Vec<(String, String)>) {
    for index in 0..30_u32 {
        let first = u8::try_from((index * 7) % 251).unwrap_or(0);
        let second = u8::try_from((index * 13 + 5) % 251).unwrap_or(0);
        let code = format!(
            "pub fn count_pair(data: &[u8]) -> usize {{\n    data.windows(2).filter(|w| *w == [{first}u8, {second}u8]).count()\n}}\n"
        );
        push(
            out,
            "pub fn count_pair(data: &[u8]) -> usize",
            &format!("count adjacent bytes {first} then {second} with slice windows"),
            code,
        );
        let chunk = 1 + (index % 11);
        let code = format!(
            "pub fn chunk_sum(data: &[i64]) -> i64 {{\n    data.chunks({chunk}).map(|part| part.iter().copied().sum::<i64>()).sum()\n}}\n"
        );
        push(
            out,
            "pub fn chunk_sum(data: &[i64]) -> i64",
            &format!("sum values in chunks of size {chunk} without allocation"),
            code,
        );
        let code = format!(
            "pub fn middle(data: &[i64]) -> Option<i64> {{\n    data.get({index}).copied()\n}}\n"
        );
        push(
            out,
            "pub fn middle(data: &[i64]) -> Option<i64>",
            &format!("read element at index {index} with checked slice get"),
            code,
        );
    }
    for index in 0..30_u32 {
        let side = usize::try_from(index % 7).unwrap_or(0) + 1;
        let code = format!(
            "pub fn split_halves(data: &[i64]) -> (&[i64], &[i64]) {{\n    data.split_at(data.len().min({side}))\n}}\n"
        );
        push(
            out,
            "pub fn split_halves(data: &[i64]) -> (&[i64], &[i64])",
            &format!("split slice at offset capped to {side} using split_at"),
            code,
        );
    }
    for index in 0..20_u32 {
        let target = i64::from(index) - 10;
        let code = format!(
            "pub fn find_sorted(data: &[i64], needle: i64) -> Option<usize> {{\n    data.binary_search(&needle).ok().filter(|_| needle >= {target})\n}}\n"
        );
        push(
            out,
            "pub fn find_sorted(data: &[i64], needle: i64) -> Option<usize>",
            &format!(
                "binary_search sorted slice for needle variant {index} with lower bound {target}"
            ),
            code,
        );
    }
}

pub(super) fn add_iterators(out: &mut Vec<(String, String)>) {
    for index in 0..30_u32 {
        let bias = i64::from(index) - 15;
        let code = format!(
            "pub fn shifted_sum(values: &[i64]) -> i64 {{\n    values.iter().map(|value| value.saturating_add({bias})).fold(0_i64, |acc, value| acc.saturating_add(value))\n}}\n"
        );
        push(
            out,
            "pub fn shifted_sum(values: &[i64]) -> i64",
            &format!("add bias {bias} to every item and fold with saturating_add"),
            code,
        );
        let code = format!(
            "pub fn even_count(values: &[i64]) -> usize {{\n    values.iter().filter(|value| !(**value + {bias}).is_negative() && (**value + {bias}) % 2 == 0).count()\n}}\n"
        );
        push(
            out,
            "pub fn even_count(values: &[i64]) -> usize",
            &format!("count non-negative even values after adding {bias} with iterator filter"),
            code,
        );
        let lim = usize::try_from(index % 5).unwrap_or(0) + 1;
        let code = format!(
            "pub fn first_matches(values: &[u8]) -> usize {{\n    values.iter().enumerate().take_while(|(index, _)| *index < {lim}).filter(|(_, byte)| **byte == (index as u8)).count()\n}}\n"
        );
        push(
            out,
            "pub fn first_matches(values: &[u8]) -> usize",
            &format!("enumerate bytes and filter matches within prefix limit {lim}"),
            code,
        );
    }
}
