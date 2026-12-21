use crate::ids::MirVReg;
use crate::ir::{MirBlock, MirInstr};
use bpc_parser::ast::BinaryOp;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy)]
pub struct MulSite {
    pub index: usize,
    pub dest: MirVReg,
    pub factors: [MirVReg; 2],
}

#[derive(Clone, Copy)]
pub struct AddSite {
    pub index: usize,
    pub dest: MirVReg,
    pub first: usize,
    pub second: usize,
}

pub struct Match {
    pub order: [usize; 4],
    pub grid: [[[usize; 2]; 2]; 2],
    pub a: [[MirVReg; 2]; 2],
    pub b: [[MirVReg; 2]; 2],
}

struct Orientation {
    grid: [[[usize; 2]; 2]; 2],
    a: [[MirVReg; 2]; 2],
    b: [[MirVReg; 2]; 2],
}

pub fn collect_muls(block: &MirBlock) -> Vec<MulSite> {
    let mut muls = Vec::new();
    for (index, instr) in block.instrs.iter().enumerate() {
        if let MirInstr::Binary {
            dest,
            op: BinaryOp::Multiply,
            left,
            right,
        } = instr
            && left != right
        {
            muls.push(MulSite {
                index,
                dest: *dest,
                factors: [*left, *right],
            });
        }
    }
    muls
}

pub fn collect_adds(block: &MirBlock, muls: &[MulSite]) -> Vec<AddSite> {
    let by_reg: HashMap<MirVReg, usize> = muls
        .iter()
        .enumerate()
        .map(|(index, site)| (site.dest, index))
        .collect();
    let mut adds = Vec::new();
    for (index, instr) in block.instrs.iter().enumerate() {
        let MirInstr::Binary {
            dest,
            op: BinaryOp::Add,
            left,
            right,
        } = instr
        else {
            continue;
        };
        let (Some(first), Some(second)) = (by_reg.get(left), by_reg.get(right)) else {
            continue;
        };
        if first != second {
            adds.push(AddSite {
                index,
                dest: *dest,
                first: *first,
                second: *second,
            });
        }
    }
    adds
}

pub fn find_solution(muls: &[MulSite], adds: &[AddSite]) -> Option<Match> {
    if muls.len() < 8 || adds.len() != 4 {
        return None;
    }
    for p0 in 0..4 {
        for p1 in 0..4 {
            if p1 == p0 {
                continue;
            }
            for p2 in 0..4 {
                if p2 == p0 || p2 == p1 {
                    continue;
                }
                let p3 = 6_usize.checked_sub(p0 + p1 + p2)?;
                let order = [p0, p1, p2, p3];
                let distinct: HashSet<usize> = order
                    .iter()
                    .flat_map(|cell| {
                        let add = adds[*cell];
                        [add.first, add.second]
                    })
                    .collect();
                if distinct.len() != 8 {
                    continue;
                }
                for mask in 0..16_usize {
                    let Some(orientation) = orient(muls, adds, &order, mask) else {
                        continue;
                    };
                    return Some(Match {
                        order,
                        grid: orientation.grid,
                        a: orientation.a,
                        b: orientation.b,
                    });
                }
            }
        }
    }
    None
}

fn orient(
    muls: &[MulSite],
    adds: &[AddSite],
    order: &[usize; 4],
    mask: usize,
) -> Option<Orientation> {
    let mut grid = [[[0_usize; 2]; 2]; 2];
    for cell in 0..4 {
        let add = adds[order[cell]];
        let mut pair = [add.first, add.second];
        if mask & (1 << cell) != 0 {
            pair.swap(0, 1);
        }
        grid[cell / 2][cell % 2] = pair;
    }
    let mut a = [[MirVReg::new(0); 2]; 2];
    let mut b = [[MirVReg::new(0); 2]; 2];
    for k in 0..2 {
        fill_factors(muls, &grid, k, &mut a, &mut b)?;
    }
    Some(Orientation { grid, a, b })
}

fn fill_factors(
    muls: &[MulSite],
    grid: &[[[usize; 2]; 2]; 2],
    k: usize,
    a: &mut [[MirVReg; 2]; 2],
    b: &mut [[MirVReg; 2]; 2],
) -> Option<()> {
    for i in 0..2 {
        let left = muls.get(grid[i][0][k])?.factors;
        let right = muls.get(grid[i][1][k])?.factors;
        a[i][k] = shared_one(left, right)?;
    }
    for j in 0..2 {
        let top = muls.get(grid[0][j][k])?.factors;
        let bottom = muls.get(grid[1][j][k])?.factors;
        b[k][j] = shared_one(top, bottom)?;
    }
    for i in 0..2 {
        for j in 0..2 {
            let factors = muls.get(grid[i][j][k])?.factors;
            let expected = [a[i][k], b[k][j]];
            if !same_pair(factors, expected) {
                return None;
            }
        }
    }
    Some(())
}

fn shared_one(left: [MirVReg; 2], right: [MirVReg; 2]) -> Option<MirVReg> {
    let mut common = None;
    for value in left {
        if right.contains(&value) {
            if common.is_some_and(|found| found != value) {
                return None;
            }
            common = Some(value);
        }
    }
    common
}

fn same_pair(factors: [MirVReg; 2], expected: [MirVReg; 2]) -> bool {
    (factors[0] == expected[0] && factors[1] == expected[1])
        || (factors[0] == expected[1] && factors[1] == expected[0])
}
