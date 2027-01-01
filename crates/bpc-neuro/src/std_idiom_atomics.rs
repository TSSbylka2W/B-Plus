use super::push;

pub(super) fn add_atomics(out: &mut Vec<(String, String)>) {
    let types = ["usize", "u64", "u32", "u8"];
    let atoms = ["AtomicUsize", "AtomicU64", "AtomicU32", "AtomicU8"];
    let ops = [
        "fetch_add",
        "fetch_sub",
        "fetch_or",
        "fetch_and",
        "fetch_xor",
    ];
    let orders = ["Relaxed", "Acquire", "Release", "AcqRel", "SeqCst"];
    for index in 0..30_usize {
        let kind = index % 4;
        let op = ops[index % 5];
        let order = orders[(index / 5) % 5];
        let ty = types[kind];
        let atom = atoms[kind];
        let value = index % 17 + 1;
        let code = format!(
            "pub fn atomic_bump(cell: &std::sync::atomic::{atom}) -> {ty} {{\n    cell.{op}({value}, std::sync::atomic::Ordering::{order})\n}}\n"
        );
        push(
            out,
            &format!("pub fn atomic_bump(cell: &std::sync::atomic::{atom}) -> {ty}"),
            &format!("perform {op} with Ordering::{order} using {atom} and value {value}"),
            code,
        );
    }
}
