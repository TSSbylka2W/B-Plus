use bpc_mir::{MirBlockId, MirInstr, MirSlotId, MirVReg};

pub struct Remap {
    pub vregs: usize,
    pub slots: usize,
    pub blocks: usize,
}

impl Remap {
    pub fn vreg(&self, vreg: MirVReg) -> MirVReg {
        MirVReg::new(self.vregs + vreg.index())
    }

    pub fn slot(&self, slot: MirSlotId) -> MirSlotId {
        MirSlotId::new(self.slots + slot.index())
    }

    pub fn block(&self, block: MirBlockId) -> MirBlockId {
        MirBlockId::new(self.blocks + block.index())
    }
}

pub fn remap_instr(instr: &MirInstr, map: &Remap) -> MirInstr {
    let v = |item: &MirVReg| map.vreg(*item);
    match instr {
        MirInstr::Const { dest, value } => MirInstr::Const {
            dest: v(dest),
            value: value.clone(),
        },
        MirInstr::Copy { dest, source } => MirInstr::Copy {
            dest: v(dest),
            source: v(source),
        },
        MirInstr::Binary {
            dest,
            op,
            left,
            right,
        } => MirInstr::Binary {
            dest: v(dest),
            op: *op,
            left: v(left),
            right: v(right),
        },
        MirInstr::VectorBinary {
            dest,
            op,
            left,
            right,
            ty,
        } => MirInstr::VectorBinary {
            dest: v(dest),
            op: *op,
            left: v(left),
            right: v(right),
            ty: ty.clone(),
        },
        MirInstr::VectorUnary {
            dest,
            op,
            operand,
            ty,
        } => MirInstr::VectorUnary {
            dest: v(dest),
            op: *op,
            operand: v(operand),
            ty: ty.clone(),
        },
        MirInstr::VectorCompare {
            dest,
            op,
            left,
            right,
            ty,
        } => MirInstr::VectorCompare {
            dest: v(dest),
            op: *op,
            left: v(left),
            right: v(right),
            ty: ty.clone(),
        },
        MirInstr::ScanEq {
            dest,
            source,
            byte,
            ty,
        } => MirInstr::ScanEq {
            dest: v(dest),
            source: v(source),
            byte: v(byte),
            ty: ty.clone(),
        },
        _ => remap_instr_mid(instr, map),
    }
}

fn remap_instr_mid(instr: &MirInstr, map: &Remap) -> MirInstr {
    let v = |item: &MirVReg| map.vreg(*item);
    match instr {
        MirInstr::ShuffleLut {
            dest,
            data,
            table,
            ty,
        } => MirInstr::ShuffleLut {
            dest: v(dest),
            data: v(data),
            table: v(table),
            ty: ty.clone(),
        },
        MirInstr::Unary { dest, op, operand } => MirInstr::Unary {
            dest: v(dest),
            op: *op,
            operand: v(operand),
        },
        MirInstr::Cast {
            dest,
            operand,
            target,
        } => MirInstr::Cast {
            dest: v(dest),
            operand: v(operand),
            target: target.clone(),
        },
        MirInstr::MulHigh { dest, left, right } => MirInstr::MulHigh {
            dest: v(dest),
            left: v(left),
            right: v(right),
        },
        MirInstr::FuncAddr { dest, function } => MirInstr::FuncAddr {
            dest: v(dest),
            function: *function,
        },
        MirInstr::Call {
            dest,
            callee,
            args,
            sret,
        } => MirInstr::Call {
            dest: dest.map(|item| v(&item)),
            callee: v(callee),
            args: args.iter().map(|item| map.vreg(*item)).collect(),
            sret: sret.map(|item| v(&item)),
        },
        _ => remap_instr_mem(instr, map),
    }
}

fn remap_instr_mem(instr: &MirInstr, map: &Remap) -> MirInstr {
    let v = |item: &MirVReg| map.vreg(*item);
    match instr {
        MirInstr::SlotAddr { dest, slot } => MirInstr::SlotAddr {
            dest: v(dest),
            slot: map.slot(*slot),
        },
        MirInstr::GlobalAddr { dest, global } => MirInstr::GlobalAddr {
            dest: v(dest),
            global: *global,
        },
        MirInstr::Offset { dest, base, bytes } => MirInstr::Offset {
            dest: v(dest),
            base: v(base),
            bytes: *bytes,
        },
        MirInstr::Index {
            dest,
            base,
            index,
            scale,
        } => MirInstr::Index {
            dest: v(dest),
            base: v(base),
            index: v(index),
            scale: *scale,
        },
        MirInstr::Load { dest, address, ty } => MirInstr::Load {
            dest: v(dest),
            address: v(address),
            ty: ty.clone(),
        },
        MirInstr::Store { address, value, ty } => MirInstr::Store {
            address: v(address),
            value: v(value),
            ty: ty.clone(),
        },
        MirInstr::LoadBe {
            dest,
            address,
            kind,
        } => MirInstr::LoadBe {
            dest: v(dest),
            address: v(address),
            kind: *kind,
        },
        MirInstr::StoreBe {
            address,
            value,
            kind,
        } => MirInstr::StoreBe {
            address: v(address),
            value: v(value),
            kind: *kind,
        },
        MirInstr::MemCopy {
            dest,
            source,
            bytes,
        } => MirInstr::MemCopy {
            dest: v(dest),
            source: v(source),
            bytes: *bytes,
        },
        MirInstr::Zero { address, bytes } => MirInstr::Zero {
            address: v(address),
            bytes: *bytes,
        },
        MirInstr::BoundsCheck { index, length } => MirInstr::BoundsCheck {
            index: v(index),
            length: v(length),
        },
        MirInstr::Opaque { dest, name, def } => MirInstr::Opaque {
            dest: v(dest),
            name: name.clone(),
            def: *def,
        },
        MirInstr::ReadEvent { dest, events } => MirInstr::ReadEvent {
            dest: v(dest),
            events: events.clone(),
        },
        _ => remap_instr_tail(instr, map),
    }
}

fn remap_instr_tail(instr: &MirInstr, map: &Remap) -> MirInstr {
    let v = |item: &MirVReg| map.vreg(*item);
    match instr {
        MirInstr::Select {
            dest,
            condition,
            then_value,
            else_value,
        } => MirInstr::Select {
            dest: v(dest),
            condition: v(condition),
            then_value: v(then_value),
            else_value: v(else_value),
        },
        MirInstr::Prefetch { address, locality } => MirInstr::Prefetch {
            address: v(address),
            locality: *locality,
        },
        MirInstr::VectorSimd {
            dest,
            kind,
            left,
            right,
            ty,
        } => MirInstr::VectorSimd {
            dest: v(dest),
            kind: *kind,
            left: v(left),
            right: v(right),
            ty: ty.clone(),
        },
        other => other.clone(),
    }
}
