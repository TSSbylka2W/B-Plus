use crate::ids::MirVReg;
use crate::opt_conv_fft_sites::{AddSite, Candidate, ConvMatch, MulSite};
use std::collections::{BTreeSet, HashMap, HashSet};

struct Chosen {
    products: Vec<usize>,
    removed: Vec<usize>,
    dests: HashSet<MirVReg>,
}

struct Bipartite {
    class0: Vec<usize>,
    class1: Vec<usize>,
    product_ab: HashMap<usize, (usize, usize)>,
}

fn collect_chosen(
    cands: &[Candidate],
    chosen: &[usize],
    muls: &[MulSite],
    adds: &[AddSite],
) -> Option<Chosen> {
    let mut products = Vec::new();
    let mut removed = Vec::new();
    let mut dests = HashSet::new();
    for &choice in chosen {
        let cand = cands.get(choice)?;
        if !dests.insert(cand.root_dest) {
            return None;
        }
        for &product in &cand.products {
            let site = muls.get(product)?;
            if !dests.insert(site.dest) || products.contains(&product) {
                return None;
            }
            products.push(product);
        }
        for &internal in &cand.internal {
            if !dests.insert(adds.get(internal)?.dest) {
                return None;
            }
        }
        removed.extend(cand.removed.iter().copied());
    }
    if products.len() != 16 || removed.len() != 28 {
        return None;
    }
    let unique_removed: HashSet<usize> = removed.iter().copied().collect();
    if unique_removed.len() != 28 {
        return None;
    }
    Some(Chosen {
        products,
        removed,
        dests,
    })
}

fn collect_leaves(
    chosen: &Chosen,
    muls: &[MulSite],
    uses: &[u32],
) -> Option<(Vec<MirVReg>, HashMap<MirVReg, usize>)> {
    let mut leaf_set = BTreeSet::new();
    for &product in &chosen.products {
        let site = muls.get(product)?;
        if uses.get(site.dest.index()).copied() != Some(1) || site.left == site.right {
            return None;
        }
        leaf_set.insert(site.left);
        leaf_set.insert(site.right);
    }
    if leaf_set.len() != 8 || leaf_set.iter().any(|leaf| chosen.dests.contains(leaf)) {
        return None;
    }
    let leaves: Vec<MirVReg> = leaf_set.into_iter().collect();
    let index_of: HashMap<MirVReg, usize> = leaves
        .iter()
        .enumerate()
        .map(|(index, reg)| (*reg, index))
        .collect();
    Some((leaves, index_of))
}

fn bipartition(
    chosen: &Chosen,
    index_of: &HashMap<MirVReg, usize>,
    muls: &[MulSite],
) -> Option<Bipartite> {
    let mut adjacency = vec![Vec::new(); 8];
    let mut edge_pairs = HashSet::new();
    for &product in &chosen.products {
        let site = muls.get(product)?;
        let left = *index_of.get(&site.left)?;
        let right = *index_of.get(&site.right)?;
        if !edge_pairs.insert((left.min(right), left.max(right))) {
            return None;
        }
        adjacency[left].push(right);
        adjacency[right].push(left);
    }
    let mut color = [-1_i8; 8];
    color[0] = 0;
    let mut stack = vec![0usize];
    while let Some(node) = stack.pop() {
        for &next in &adjacency[node] {
            if color[next] == -1 {
                color[next] = 1 - color[node];
                stack.push(next);
            } else if color[next] == color[node] {
                return None;
            }
        }
    }
    if color.iter().any(|&value| value < 0) {
        return None;
    }
    let class0: Vec<usize> = (0..8).filter(|i| color[*i] == 0).collect();
    let class1: Vec<usize> = (0..8).filter(|i| color[*i] == 1).collect();
    if class0.len() != 4 || class1.len() != 4 {
        return None;
    }
    let mut a_pos = [0usize; 8];
    for (index, &leaf) in class0.iter().enumerate() {
        a_pos[leaf] = index;
    }
    let mut b_pos = [0usize; 8];
    for (index, &leaf) in class1.iter().enumerate() {
        b_pos[leaf] = index;
    }
    let mut product_ab = HashMap::new();
    let mut ab_seen = [[false; 4]; 4];
    for &product in &chosen.products {
        let site = muls.get(product)?;
        let left = *index_of.get(&site.left)?;
        let right = *index_of.get(&site.right)?;
        let (ai, bi) = if color[left] == 0 {
            (a_pos[left], b_pos[right])
        } else {
            (a_pos[right], b_pos[left])
        };
        if ab_seen[ai][bi] {
            return None;
        }
        ab_seen[ai][bi] = true;
        product_ab.insert(product, (ai, bi));
    }
    if !ab_seen.iter().flatten().all(|seen| *seen) {
        return None;
    }
    Some(Bipartite {
        class0,
        class1,
        product_ab,
    })
}

fn is_four_cycle(perm: &[usize; 4]) -> bool {
    let first = perm[0];
    let second = perm[first];
    let third = perm[second];
    let back = perm[third];
    back == 0
        && first != 0
        && second != 0
        && third != 0
        && first != second
        && first != third
        && second != third
}

fn build_matchings(
    cands: &[Candidate],
    chosen: &[usize],
    graph: &Bipartite,
) -> Option<Vec<[usize; 4]>> {
    let mut matchings = Vec::new();
    for &choice in chosen {
        let cand = cands.get(choice)?;
        let mut partner = [usize::MAX; 4];
        let mut seen_b = [false; 4];
        for &product in &cand.products {
            let (ai, bi) = *graph.product_ab.get(&product)?;
            if partner[ai] != usize::MAX || seen_b[bi] {
                return None;
            }
            partner[ai] = bi;
            seen_b[bi] = true;
        }
        if partner.contains(&usize::MAX) || seen_b.contains(&false) {
            return None;
        }
        matchings.push(partner);
    }
    Some(matchings)
}

fn assemble(
    cands: &[Candidate],
    chosen: &[usize],
    graph: &Bipartite,
    chosen_data: &Chosen,
    leaves: &[MirVReg],
) -> Option<ConvMatch> {
    let matchings = build_matchings(cands, chosen, graph)?;
    let reference = *matchings.first()?;
    let mut inverse = [0usize; 4];
    for j in 0..4 {
        inverse[reference[j]] = j;
    }
    let mut relative = [[0usize; 4]; 4];
    for (k, matching) in matchings.iter().enumerate() {
        for i in 0..4 {
            relative[k][i] = inverse[matching[i]];
        }
    }
    if relative[0] != [0, 1, 2, 3] {
        return None;
    }
    let generator_index = (1..4).find(|&k| is_four_cycle(&relative[k]))?;
    let generator = relative[generator_index];
    let mut powers = [[0usize; 4]; 4];
    powers[0] = [0, 1, 2, 3];
    for t in 1..4 {
        for i in 0..4 {
            powers[t][i] = generator[powers[t - 1][i]];
        }
    }
    let mut shifts = [usize::MAX; 4];
    let mut seen_r = [false; 4];
    for k in 0..4 {
        let r = (0..4).find(|&t| relative[k] == powers[t])?;
        if seen_r[r] {
            return None;
        }
        seen_r[r] = true;
        shifts[k] = r;
    }
    let mut a_order = [0usize; 4];
    for u in 1..4 {
        a_order[u] = generator[a_order[u - 1]];
    }
    let a_arr = a_order.map(|u| leaves[graph.class0[u]]);
    let b_prime = [0usize, 1, 2, 3].map(|u| leaves[graph.class1[reference[a_order[u]]]]);
    let b_arr = [b_prime[0], b_prime[3], b_prime[2], b_prime[1]];
    let mut outputs = [MirVReg::new(0); 4];
    let mut filled = [false; 4];
    for k in 0..4 {
        let dest = cands.get(chosen[k])?.root_dest;
        let index = (4 - shifts[k]) % 4;
        if filled[index] {
            return None;
        }
        filled[index] = true;
        outputs[index] = dest;
    }
    Some(ConvMatch {
        a: a_arr,
        b: b_arr,
        outputs,
        removed: chosen_data.removed.clone(),
    })
}

pub fn build_match(
    cands: &[Candidate],
    chosen: &[usize],
    muls: &[MulSite],
    adds: &[AddSite],
    uses: &[u32],
) -> Option<ConvMatch> {
    let chosen_data = collect_chosen(cands, chosen, muls, adds)?;
    let (leaves, index_of) = collect_leaves(&chosen_data, muls, uses)?;
    let graph = bipartition(&chosen_data, &index_of, muls)?;
    assemble(cands, chosen, &graph, &chosen_data, &leaves)
}
