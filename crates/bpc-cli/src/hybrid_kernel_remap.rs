use bpc_mir::{MirConst, MirFunction, MirInstr, MirVReg};
use bpc_typecheck::{IntKind, Ty};
use std::collections::{HashMap, HashSet};

pub struct HostDefs {
    body: HashMap<MirVReg, MirInstr>,
    outside: HashMap<MirVReg, MirInstr>,
}

pub struct RemapBinds {
    pub iv: MirVReg,
    pub idx: MirVReg,
    pub src_param: MirVReg,
    pub dst_param: MirVReg,
    pub limit_param: MirVReg,
    pub k_src: MirVReg,
    pub k_dst: MirVReg,
    pub k_count: MirVReg,
    pub load_index: MirVReg,
    pub store_index: MirVReg,
    pub load_regs: HashSet<MirVReg>,
    pub store_regs: HashSet<MirVReg>,
}

pub struct BodyPlan {
    pub src_param: MirVReg,
    pub dst_param: MirVReg,
    pub src_ty: Ty,
    pub dst_ty: Ty,
    pub load_base: MirVReg,
    pub store_base: MirVReg,
    pub load_index: MirVReg,
    pub store_index: MirVReg,
}

#[derive(Clone, Copy)]
enum Role {
    None,
    Load,
    Store,
}

pub fn i64_ty() -> Ty {
    Ty::Int(IntKind::I64)
}

pub fn ptr_i64_ty() -> Ty {
    Ty::Ptr(Box::new(i64_ty()))
}

fn dest_of(instr: &MirInstr) -> Option<MirVReg> {
    match instr {
        MirInstr::Const { dest, .. }
        | MirInstr::Copy { dest, .. }
        | MirInstr::Binary { dest, .. }
        | MirInstr::Unary { dest, .. }
        | MirInstr::Cast { dest, .. }
        | MirInstr::Select { dest, .. }
        | MirInstr::Index { dest, .. }
        | MirInstr::Load { dest, .. } => Some(*dest),
        _ => None,
    }
}

pub fn collect_defs(function: &MirFunction, body_index: usize, iv: MirVReg) -> HostDefs {
    let mut body = HashMap::new();
    let mut outside = HashMap::new();
    for (index, block) in function.blocks.iter().enumerate() {
        for instr in &block.instrs {
            if let Some(dest) = dest_of(instr) {
                if index == body_index {
                    body.insert(dest, instr.clone());
                } else if dest != iv {
                    outside.insert(dest, instr.clone());
                }
            }
        }
    }
    HostDefs { body, outside }
}

impl HostDefs {
    fn lookup(&self, reg: MirVReg) -> Option<&MirInstr> {
        self.body.get(&reg).or_else(|| self.outside.get(&reg))
    }

    pub fn resolve_root(&self, mut reg: MirVReg) -> MirVReg {
        for _ in 0..32 {
            match self.lookup(reg) {
                Some(MirInstr::Copy { source, .. }) => reg = *source,
                _ => return reg,
            }
        }
        reg
    }

    fn resolve_const(&self, mut reg: MirVReg) -> Option<u64> {
        for _ in 0..32 {
            match self.lookup(reg) {
                Some(MirInstr::Copy { source, .. }) => reg = *source,
                Some(MirInstr::Const {
                    value: MirConst::Int(bits),
                    ..
                }) => return Some(*bits),
                _ => return None,
            }
        }
        None
    }
}

fn index_parts(instr: &MirInstr) -> Option<(MirVReg, MirVReg)> {
    match instr {
        MirInstr::Index {
            base,
            index,
            scale: 8,
            ..
        } => Some((*base, *index)),
        _ => None,
    }
}

fn body_allowed(instr: &MirInstr) -> bool {
    match instr {
        MirInstr::Const {
            value: MirConst::Int(_),
            ..
        }
        | MirInstr::Copy { .. }
        | MirInstr::Binary { .. }
        | MirInstr::Unary { .. }
        | MirInstr::Cast { .. }
        | MirInstr::Select { .. } => true,
        MirInstr::Index { scale: 8, .. } => true,
        MirInstr::Load { ty, .. } | MirInstr::Store { ty, .. } => *ty == i64_ty(),
        _ => false,
    }
}

fn param_position(function: &MirFunction, reg: MirVReg) -> Option<usize> {
    function.params.iter().position(|entry| *entry == reg)
}

pub fn analyze_body(
    function: &MirFunction,
    defs: &HostDefs,
    iv: MirVReg,
    body_instrs: &[MirInstr],
) -> Option<BodyPlan> {
    let mut loads = 0_usize;
    let mut stores = 0_usize;
    let mut load_addr = None;
    let mut store_addr = None;
    for instr in body_instrs {
        if !body_allowed(instr) {
            return None;
        }
        match instr {
            MirInstr::Load { address, .. } => {
                loads += 1;
                load_addr = Some(*address);
            }
            MirInstr::Store { address, .. } => {
                stores += 1;
                store_addr = Some(*address);
            }
            _ => {}
        }
    }
    if loads != 1 || stores != 1 {
        return None;
    }
    let (load_base, load_index_reg) = index_parts(defs.body.get(&load_addr?)?)?;
    let (store_base, store_index_reg) = index_parts(defs.body.get(&store_addr?)?)?;
    if defs.resolve_root(load_index_reg) != iv || defs.resolve_root(store_index_reg) != iv {
        return None;
    }
    let src_root = defs.resolve_root(load_base);
    let dst_root = defs.resolve_root(store_base);
    let src_param = *function.params.get(param_position(function, src_root)?)?;
    let dst_param = *function.params.get(param_position(function, dst_root)?)?;
    let src_ty = function.vregs.get(src_param.index())?.ty.clone();
    let dst_ty = function.vregs.get(dst_param.index())?.ty.clone();
    if src_ty != ptr_i64_ty() || dst_ty != ptr_i64_ty() {
        return None;
    }
    Some(BodyPlan {
        src_param,
        dst_param,
        src_ty,
        dst_ty,
        load_base,
        store_base,
        load_index: load_addr?,
        store_index: store_addr?,
    })
}

pub fn chain_regs(defs: &HostDefs, start: MirVReg) -> HashSet<MirVReg> {
    let mut marked = HashSet::new();
    let mut current = start;
    for _ in 0..32 {
        match defs.body.get(&current) {
            Some(MirInstr::Copy { source, .. }) => {
                marked.insert(current);
                current = *source;
            }
            _ => break,
        }
    }
    marked
}

fn map_root(root: MirVReg, binds: &RemapBinds, role: Role) -> Option<MirVReg> {
    if root == binds.iv {
        return Some(binds.idx);
    }
    if root == binds.src_param && root == binds.dst_param {
        return Some(match role {
            Role::Store => binds.k_dst,
            Role::None | Role::Load => binds.k_src,
        });
    }
    if root == binds.src_param {
        return Some(binds.k_src);
    }
    if root == binds.dst_param {
        return Some(binds.k_dst);
    }
    (root == binds.limit_param).then_some(binds.k_count)
}

fn remap_operand(
    reg: MirVReg,
    defs: &HostDefs,
    binds: &RemapBinds,
    role: Role,
    extra: &mut Vec<MirInstr>,
    seen: &mut HashSet<MirVReg>,
) -> Option<MirVReg> {
    if defs.body.contains_key(&reg) {
        return Some(reg);
    }
    let root = defs.resolve_root(reg);
    if let Some(mapped) = map_root(root, binds, role) {
        return Some(mapped);
    }
    let bits = defs.resolve_const(reg)?;
    if seen.insert(reg) {
        extra.push(MirInstr::Const {
            dest: reg,
            value: MirConst::Int(bits),
        });
    }
    Some(reg)
}

fn copy_role(dest: MirVReg, binds: &RemapBinds) -> Role {
    if binds.load_regs.contains(&dest) {
        Role::Load
    } else if binds.store_regs.contains(&dest) {
        Role::Store
    } else {
        Role::None
    }
}

fn index_role(dest: MirVReg, binds: &RemapBinds) -> Role {
    if dest == binds.load_index {
        Role::Load
    } else if dest == binds.store_index {
        Role::Store
    } else {
        Role::None
    }
}

fn remap_instr(
    instr: &MirInstr,
    defs: &HostDefs,
    binds: &RemapBinds,
    extra: &mut Vec<MirInstr>,
    seen: &mut HashSet<MirVReg>,
) -> Option<MirInstr> {
    let mut map = |reg: MirVReg, role: Role| remap_operand(reg, defs, binds, role, extra, seen);
    let out = match instr {
        MirInstr::Const { .. } => instr.clone(),
        MirInstr::Copy { dest, source } => MirInstr::Copy {
            dest: *dest,
            source: map(*source, copy_role(*dest, binds))?,
        },
        MirInstr::Binary {
            dest,
            op,
            left,
            right,
        } => MirInstr::Binary {
            dest: *dest,
            op: *op,
            left: map(*left, Role::None)?,
            right: map(*right, Role::None)?,
        },
        MirInstr::Unary { dest, op, operand } => MirInstr::Unary {
            dest: *dest,
            op: *op,
            operand: map(*operand, Role::None)?,
        },
        MirInstr::Cast {
            dest,
            operand,
            target,
        } => MirInstr::Cast {
            dest: *dest,
            operand: map(*operand, Role::None)?,
            target: target.clone(),
        },
        MirInstr::Select {
            dest,
            condition,
            then_value,
            else_value,
        } => MirInstr::Select {
            dest: *dest,
            condition: map(*condition, Role::None)?,
            then_value: map(*then_value, Role::None)?,
            else_value: map(*else_value, Role::None)?,
        },
        MirInstr::Index {
            dest,
            base,
            index,
            scale,
        } => MirInstr::Index {
            dest: *dest,
            base: map(*base, index_role(*dest, binds))?,
            index: map(*index, Role::None)?,
            scale: *scale,
        },
        MirInstr::Load { dest, address, ty } => MirInstr::Load {
            dest: *dest,
            address: map(*address, Role::None)?,
            ty: ty.clone(),
        },
        MirInstr::Store { address, value, ty } => MirInstr::Store {
            address: map(*address, Role::None)?,
            value: map(*value, Role::None)?,
            ty: ty.clone(),
        },
        _ => return None,
    };
    if let Some(dest) = dest_of(&out)
        && (dest == binds.iv
            || dest == binds.src_param
            || dest == binds.dst_param
            || dest == binds.limit_param)
    {
        return None;
    }
    Some(out)
}

pub fn build_body(
    body: &[MirInstr],
    defs: &HostDefs,
    binds: &RemapBinds,
) -> Option<(Vec<MirInstr>, Vec<MirInstr>)> {
    let mut extra = Vec::new();
    let mut seen = HashSet::new();
    let mut out = Vec::with_capacity(body.len());
    for instr in body {
        out.push(remap_instr(instr, defs, binds, &mut extra, &mut seen)?);
    }
    Some((extra, out))
}

pub fn limit_param(
    function: &MirFunction,
    defs: &HostDefs,
    limit: MirVReg,
) -> Option<MirVReg> {
    let root = defs.resolve_root(limit);
    let position = param_position(function, root)?;
    let param = *function.params.get(position)?;
    (function.vregs.get(param.index())?.ty == i64_ty()).then_some(param)
}
