use crate::ids::MirVReg;
use crate::ir::{MirConst, MirFunction, MirInstr, MirVRegInfo};
use crate::opt_bitplane::BlockState;
use crate::opt_bitplane_sym::{Value, binary_value, is_complement, simplify_not, supported_binary};
use bpc_parser::ast::{BinaryOp, UnaryOp};
use bpc_typecheck::{IntKind, Ty};

pub struct VectorUnaryInfo {
    pub dest: MirVReg,
    pub op: UnaryOp,
    pub operand: MirVReg,
    pub ty: Ty,
}

pub struct VectorBinaryInfo {
    pub dest: MirVReg,
    pub op: BinaryOp,
    pub left: MirVReg,
    pub right: MirVReg,
    pub ty: Ty,
}

pub struct VectorCompareInfo {
    pub dest: MirVReg,
    pub op: BinaryOp,
    pub left: MirVReg,
    pub right: MirVReg,
    pub ty: Ty,
}

pub fn slot_words(bytes: u64) -> Option<usize> {
    match bytes {
        16 => Some(2),
        32 => Some(4),
        _ => None,
    }
}

struct Shape {
    element_bytes: usize,
    lanes: usize,
    words: usize,
    bytes: u64,
}

struct Dest {
    reg: MirVReg,
    slot: usize,
}

fn vector_shape(ty: &Ty) -> Option<Shape> {
    let (kind, lanes) = ty.vector_int_parts()?;
    let element_bytes = usize::try_from(kind.size()).ok()?;
    let lanes = usize::from(lanes);
    let bytes = element_bytes.checked_mul(lanes)?;
    if bytes != 16 && bytes != 32 {
        return None;
    }
    Some(Shape {
        element_bytes,
        lanes,
        words: bytes / 8,
        bytes: u64::try_from(bytes).ok()?,
    })
}

fn new_u64(function: &mut MirFunction) -> MirVReg {
    let reg = MirVReg::new(function.vregs.len());
    function.vregs.push(MirVRegInfo {
        ty: Ty::Int(IntKind::U64),
        unique: false,
        disjoint: false,
    });
    reg
}

fn emit_bytes(
    function: &mut MirFunction,
    out: &mut Vec<MirInstr>,
    dest: MirVReg,
    data: &[u64],
    bytes: u64,
) {
    if data.iter().all(|word| *word == 0) {
        out.push(MirInstr::Zero {
            address: dest,
            bytes,
        });
        return;
    }
    for (index, word) in data.iter().enumerate() {
        let address = if index == 0 {
            dest
        } else {
            let offset = new_u64(function);
            let displacement = i64::try_from(index.saturating_mul(8)).unwrap_or(0);
            out.push(MirInstr::Offset {
                dest: offset,
                base: dest,
                bytes: displacement,
            });
            offset
        };
        let value = new_u64(function);
        out.push(MirInstr::Const {
            dest: value,
            value: MirConst::Int(*word),
        });
        out.push(MirInstr::Store {
            address,
            value,
            ty: Ty::Int(IntKind::U64),
        });
    }
}

impl BlockState {
    fn read_operand(&mut self, reg: MirVReg) -> Value {
        let Some(&slot) = self.ptr_slot.get(&reg) else {
            return Value::Unknown(self.fresh_id());
        };
        self.read_slot(slot)
    }

    fn operand_pair(&mut self, left: MirVReg, right: MirVReg) -> (Value, Value) {
        if left == right {
            let value = self.read_operand(left);
            (value.clone(), value)
        } else {
            (self.read_operand(left), self.read_operand(right))
        }
    }

    fn finish_vector(
        &mut self,
        function: &mut MirFunction,
        dest: &Dest,
        shape: &Shape,
        value: Value,
        original: MirInstr,
        out: &mut Vec<MirInstr>,
    ) {
        if self.slot_value.get(&dest.slot) == Some(&value) {
            self.changed = true;
            return;
        }
        let mut handled = false;
        if let Value::Bytes(data) = &value {
            emit_bytes(function, out, dest.reg, data, shape.bytes);
            handled = true;
            self.changed = true;
        }
        if !handled
            && let Some(&source_slot) = self.value_slot.get(&value)
            && let Some(&source_ptr) = self.slot_ptr.get(&source_slot)
            && source_slot != dest.slot
        {
            if source_ptr != dest.reg {
                out.push(MirInstr::MemCopy {
                    dest: dest.reg,
                    source: source_ptr,
                    bytes: shape.bytes,
                });
            }
            handled = true;
            self.changed = true;
        }
        if !handled {
            out.push(original);
        }
        self.set_slot(dest.slot, value);
    }

    pub fn process_vector_unary(
        &mut self,
        function: &mut MirFunction,
        info: &VectorUnaryInfo,
        original: MirInstr,
        out: &mut Vec<MirInstr>,
    ) {
        let Some(&dest_slot) = self.ptr_slot.get(&info.dest) else {
            self.invalidate_all();
            out.push(original);
            return;
        };
        let Some(shape) = vector_shape(&info.ty) else {
            self.forget_value(dest_slot);
            out.push(original);
            return;
        };
        if info.op != UnaryOp::BitNot {
            self.forget_value(dest_slot);
            out.push(original);
            return;
        }
        let operand = self.read_operand(info.operand);
        let value = simplify_not(operand);
        let dest = Dest {
            reg: info.dest,
            slot: dest_slot,
        };
        self.finish_vector(function, &dest, &shape, value, original, out);
    }

    pub fn process_vector_binary(
        &mut self,
        function: &mut MirFunction,
        info: &VectorBinaryInfo,
        original: MirInstr,
        out: &mut Vec<MirInstr>,
    ) {
        let Some(&dest_slot) = self.ptr_slot.get(&info.dest) else {
            self.invalidate_all();
            out.push(original);
            return;
        };
        let Some(shape) = vector_shape(&info.ty) else {
            self.forget_value(dest_slot);
            out.push(original);
            return;
        };
        if !supported_binary(info.op) {
            self.forget_value(dest_slot);
            out.push(original);
            return;
        }
        let (left, right) = self.operand_pair(info.left, info.right);
        let value = binary_value(
            info.op,
            left,
            right,
            shape.words,
            shape.element_bytes,
            shape.lanes,
        );
        let dest = Dest {
            reg: info.dest,
            slot: dest_slot,
        };
        self.finish_vector(function, &dest, &shape, value, original, out);
    }

    pub fn process_vector_compare(
        &mut self,
        info: &VectorCompareInfo,
        original: MirInstr,
        out: &mut Vec<MirInstr>,
    ) {
        if vector_shape(&info.ty).is_none() {
            out.push(original);
            return;
        }
        let (left, right) = self.operand_pair(info.left, info.right);
        let equal = if left == right {
            true
        } else if is_complement(&left, &right) {
            false
        } else {
            out.push(original);
            return;
        };
        let result = match info.op {
            BinaryOp::Equal => equal,
            BinaryOp::NotEqual => !equal,
            _ => {
                out.push(original);
                return;
            }
        };
        self.changed = true;
        out.push(MirInstr::Const {
            dest: info.dest,
            value: MirConst::Int(u64::from(result)),
        });
    }
}
