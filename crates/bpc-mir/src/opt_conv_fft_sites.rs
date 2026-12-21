use crate::ids::MirVReg;
use crate::ir::{MirBlock, MirInstr};
use bpc_parser::ast::BinaryOp;
use std::collections::{HashMap, HashSet};

const MAX_SITES: usize = 64;
const MAX_CANDIDATES: usize = 16;

#[derive(Clone, Copy)]
pub struct MulSite {
    pub pos: usize,
    pub dest: MirVReg,
    pub left: MirVReg,
    pub right: MirVReg,
}

#[derive(Clone, Copy)]
pub struct AddSite {
    pub pos: usize,
    pub dest: MirVReg,
    pub left: MirVReg,
    pub right: MirVReg,
}

pub struct ConvMatch {
    pub a: [MirVReg; 4],
    pub b: [MirVReg; 4],
    pub outputs: [MirVReg; 4],
    pub removed: Vec<usize>,
}

pub struct Candidate {
    pub root_dest: MirVReg,
    pub products: Vec<usize>,
    pub internal: Vec<usize>,
    pub removed: Vec<usize>,
}

pub fn collect_sites(block: &MirBlock, defs: &[u32]) -> Option<(Vec<MulSite>, Vec<AddSite>)> {
    let mut muls = Vec::new();
    let mut adds = Vec::new();
    for (pos, instr) in block.instrs.iter().enumerate() {
        if let MirInstr::Binary {
            dest,
            op,
            left,
            right,
        } = instr
            && defs.get(dest.index()).copied() == Some(1)
        {
            let site = MulSite {
                pos,
                dest: *dest,
                left: *left,
                right: *right,
            };
            match op {
                BinaryOp::Multiply => muls.push(site),
                BinaryOp::Add => adds.push(AddSite {
                    pos,
                    dest: *dest,
                    left: *left,
                    right: *right,
                }),
                _ => {}
            }
        }
    }
    if muls.len().saturating_add(adds.len()) > MAX_SITES {
        return None;
    }
    Some((muls, adds))
}

struct Expander<'a> {
    muls: &'a [MulSite],
    mul_map: &'a HashMap<MirVReg, usize>,
    adds: &'a [AddSite],
    add_map: &'a HashMap<MirVReg, usize>,
    uses: &'a [u32],
    root_pos: usize,
}

impl Expander<'_> {
    fn expand(
        &self,
        reg: MirVReg,
        depth: usize,
        products: &mut Vec<usize>,
        internal: &mut Vec<usize>,
        removed: &mut Vec<usize>,
        seen: &mut HashSet<usize>,
    ) -> bool {
        if let Some(&index) = self.mul_map.get(&reg) {
            if products.contains(&index) || products.len() >= 4 {
                return false;
            }
            if self.muls[index].pos >= self.root_pos {
                return false;
            }
            products.push(index);
            removed.push(self.muls[index].pos);
            return true;
        }
        if depth >= 2 {
            return false;
        }
        let Some(&index) = self.add_map.get(&reg) else {
            return false;
        };
        let site = self.adds[index];
        if site.pos >= self.root_pos
            || self.uses.get(site.dest.index()).copied() != Some(1)
            || internal.len() >= 2
            || !seen.insert(index)
            || removed.len() >= 6
        {
            return false;
        }
        internal.push(index);
        removed.push(site.pos);
        self.expand(site.left, depth + 1, products, internal, removed, seen)
            && self.expand(site.right, depth + 1, products, internal, removed, seen)
    }
}

pub fn find_candidates(muls: &[MulSite], adds: &[AddSite], uses: &[u32]) -> Option<Vec<Candidate>> {
    let mul_map: HashMap<MirVReg, usize> = muls
        .iter()
        .enumerate()
        .map(|(index, site)| (site.dest, index))
        .collect();
    let add_map: HashMap<MirVReg, usize> = adds
        .iter()
        .enumerate()
        .map(|(index, site)| (site.dest, index))
        .collect();
    let expander = Expander {
        muls,
        mul_map: &mul_map,
        adds,
        add_map: &add_map,
        uses,
        root_pos: 0,
    };
    let mut candidates = Vec::new();
    for (root_index, root) in adds.iter().enumerate() {
        let local = Expander {
            root_pos: root.pos,
            ..expander
        };
        let mut products = Vec::new();
        let mut internal = Vec::new();
        let mut removed = Vec::new();
        let mut seen = HashSet::new();
        let left_ok = local.expand(
            root.left,
            0,
            &mut products,
            &mut internal,
            &mut removed,
            &mut seen,
        );
        let right_ok = if left_ok {
            local.expand(
                root.right,
                0,
                &mut products,
                &mut internal,
                &mut removed,
                &mut seen,
            )
        } else {
            false
        };
        if !right_ok {
            continue;
        }
        if products.len() != 4 || internal.len() != 2 || removed.len() != 6 {
            continue;
        }
        let root_site = &adds[root_index];
        removed.push(root_site.pos);
        candidates.push(Candidate {
            root_dest: root_site.dest,
            products,
            internal,
            removed,
        });
        if candidates.len() >= MAX_CANDIDATES {
            break;
        }
    }
    if candidates.len() < 4 {
        return None;
    }
    Some(candidates)
}
