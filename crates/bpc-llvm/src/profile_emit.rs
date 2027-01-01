use crate::context::Module;
use crate::emit_fn::FnEmitter;
use crate::support::escape_bytes;
use bpc_hir::FunctionId;
use bpc_mir::{MirBlock, MirProgram};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::io::Write as _;

thread_local! {
    static PROFILE_HITS: RefCell<Option<HashMap<String, Vec<u64>>>> = const { RefCell::new(None) };
}

pub fn set_profile_hits<S: std::hash::BuildHasher>(hits: Option<HashMap<String, Vec<u64>, S>>) {
    PROFILE_HITS.with(|slot| *slot.borrow_mut() = hits.map(|map| map.into_iter().collect()));
}

fn weight(value: u64) -> i32 {
    let capped = value.min(1_000_000_000);
    if capped == 0 {
        1
    } else {
        i32::try_from(capped).unwrap_or(1_000_000_000)
    }
}

pub fn branch_weights(
    module: &mut Module,
    function: &str,
    then_block: usize,
    else_block: usize,
) -> String {
    let pair = PROFILE_HITS.with(|slot| {
        let borrowed = slot.borrow();
        let hits = borrowed.as_ref()?.get(function)?;
        let then = hits.get(then_block).copied().unwrap_or(0);
        let other = hits.get(else_block).copied().unwrap_or(0);
        Some((then, other))
    });
    let Some((then, other)) = pair else {
        return String::new();
    };
    if then == 0 && other == 0 {
        return String::new();
    }
    let id = module.meta.len();
    module.meta.push(format!(
        "!{id} = !{{!\"branch_weights\", i32 {}, i32 {}}}",
        weight(then),
        weight(other)
    ));
    format!(", !prof !{id}")
}

const PROFILE_PATH: &[u8] = b".bpc/profile.bin";
const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

fn block_signature(block: &MirBlock) -> u64 {
    let mut hash = FNV_OFFSET;
    let text = format!("{block:?}");
    for byte in text.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    hash
}

pub fn prepare(
    module: &mut Module,
    program: &MirProgram,
    reachable: &HashSet<FunctionId>,
) -> Vec<u8> {
    let mut meta = Vec::new();
    let mut total = 0_usize;
    for function in &program.functions {
        if !reachable.contains(&function.id) {
            continue;
        }
        module.profile_bases.insert(function.id, total);
        for (index, block) in function.blocks.iter().enumerate() {
            let signature = block_signature(block);
            let _ = writeln!(meta, "{}\t{}\t{signature:016x}", function.name, index);
            total = total.saturating_add(1);
        }
    }
    module.profile_enabled = true;
    module.profile_total = total;
    meta
}

impl FnEmitter<'_> {
    pub(crate) fn emit_profile_hit(&mut self, block_index: usize) {
        if !self.module.profile_enabled {
            return;
        }
        let Some(base) = self.module.profile_bases.get(&self.function.id).copied() else {
            return;
        };
        let total = self.module.profile_total;
        if total == 0 {
            return;
        }
        let index = base.saturating_add(block_index);
        let pointer = self.fresh();
        let old = self.fresh();
        let next = self.fresh();
        self.push(format!(
            "  {pointer} = getelementptr inbounds [{total} x i64], ptr @bpc_pgo_counts, i64 0, i64 {index}"
        ));
        self.push(format!("  {old} = load i64, ptr {pointer}, align 8"));
        self.push(format!("  {next} = add i64 {old}, 1"));
        self.push(format!("  store i64 {next}, ptr {pointer}, align 8"));
    }
}

pub fn extras(module: &Module, meta: &[u8]) -> String {
    if !module.profile_enabled || module.profile_total == 0 {
        return String::new();
    }
    let total = module.profile_total;
    let mut meta_body = meta.to_vec();
    meta_body.push(0);
    let mut path_body = PROFILE_PATH.to_vec();
    path_body.push(0);
    let meta_len = meta.len();
    let path_len = PROFILE_PATH.len();
    let count_bytes = total.saturating_mul(8);
    format!(
        "@bpc_pgo_counts = internal global [{total} x i64] zeroinitializer, align 16\n@bpc_pgo_meta = private unnamed_addr constant [{} x i8] c\"{}\", align 1\n@bpc_pgo_path = private unnamed_addr constant [{} x i8] c\"{}\", align 1\ndeclare i32 @bpc_rt_profile_write(ptr, i64, ptr, i64, ptr, i64)\ndefine void @bpc_pgo_flush() {{\nentry:\n  %result = call i32 @bpc_rt_profile_write(ptr @bpc_pgo_path, i64 {path_len}, ptr @bpc_pgo_meta, i64 {meta_len}, ptr @bpc_pgo_counts, i64 {count_bytes})\n  ret void\n}}",
        meta_body.len(),
        escape_bytes(&meta_body),
        path_body.len(),
        escape_bytes(&path_body)
    )
}
