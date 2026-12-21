use crate::ir::MirBlock;
use crate::opt_conv_fft_build::build_match;
use crate::opt_conv_fft_sites::{
    AddSite, Candidate, ConvMatch, MulSite, collect_sites, find_candidates,
};
use std::collections::HashSet;

const MAX_SEARCH: usize = 4096;

struct Context<'a> {
    muls: &'a [MulSite],
    adds: &'a [AddSite],
    uses: &'a [u32],
}

fn search(
    cands: &[Candidate],
    index: usize,
    chosen: &mut Vec<usize>,
    taken: &mut HashSet<usize>,
    ctx: &Context<'_>,
    budget: &mut usize,
    out: &mut Option<ConvMatch>,
) -> bool {
    if *budget == 0 {
        return false;
    }
    *budget -= 1;
    if chosen.len() == 4 {
        if let Some(found) = build_match(cands, chosen, ctx.muls, ctx.adds, ctx.uses) {
            *out = Some(found);
            return true;
        }
        return false;
    }
    if index >= cands.len() || cands.len() - index < 4 - chosen.len() {
        return false;
    }
    for i in index..cands.len() {
        let cand = &cands[i];
        if cand.products.iter().any(|p| taken.contains(p)) {
            continue;
        }
        chosen.push(i);
        for p in &cand.products {
            taken.insert(*p);
        }
        let found = search(cands, i + 1, chosen, taken, ctx, budget, out);
        for p in &cand.products {
            taken.remove(p);
        }
        chosen.pop();
        if found {
            return true;
        }
        if *budget == 0 {
            break;
        }
    }
    false
}

pub fn find_match(block: &MirBlock, defs: &[u32], uses: &[u32]) -> Option<ConvMatch> {
    let (muls, adds) = collect_sites(block, defs)?;
    let cands = find_candidates(&muls, &adds, uses)?;
    let ctx = Context {
        muls: &muls,
        adds: &adds,
        uses,
    };
    let mut chosen = Vec::new();
    let mut taken = HashSet::new();
    let mut result = None;
    let mut budget = MAX_SEARCH;
    search(
        &cands,
        0,
        &mut chosen,
        &mut taken,
        &ctx,
        &mut budget,
        &mut result,
    );
    result
}
