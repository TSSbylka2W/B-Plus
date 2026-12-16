use crate::error::VmError;
use crate::exec::Vm;
use crate::float::{int_to_float, truncate_float};
use bpc_hir::{BuiltinFunction, FunctionId, GlobalId};
use bpc_mir::{MirConst, MirFunction, MirVReg};
use bpc_parser::ast::{BinaryOp, UnaryOp};
use bpc_typecheck::Ty;

impl Vm<'_> {
    pub fn constant(&mut self, value: &MirConst) -> Result<u64, VmError> {
        match value {
            MirConst::Int(value) => Ok(*value),
            MirConst::Float(text) => text
                .parse::<f64>()
                .map(f64::to_bits)
                .map_err(|_| VmError::new(format!("invalid float literal `{text}`"))),
            MirConst::String(text)
            | MirConst::Char(text)
            | MirConst::Byte(text)
            | MirConst::ByteString(text) => {
                let decoded = crate::text::decode(text);
                self.intern(decoded.as_bytes())
            }
            MirConst::Null => Ok(0),
        }
    }

    fn intern(&mut self, bytes: &[u8]) -> Result<u64, VmError> {
        let key = String::from_utf8_lossy(bytes).into_owned();
        if let Some((_, address)) = self.strings.iter().find(|(text, _)| *text == key) {
            return Ok(*address);
        }
        let address = self.memory.alloc_bytes(bytes.len().saturating_add(1));
        self.memory.write_bytes(address, bytes)?;
        self.memory.write_bytes(
            address.saturating_add(u64::try_from(bytes.len()).unwrap_or(0)),
            &[0],
        )?;
        self.strings.push((key, address));
        Ok(address)
    }

    pub fn read_event(&mut self, events: &[String]) -> Result<u64, VmError> {
        loop {
            let Some(line) = self.next_line() else {
                return Ok(0);
            };
            if line.is_empty() {
                continue;
            }
            if let Some(index) = events.iter().position(|event| *event == line) {
                return Ok(u64::try_from(index.saturating_add(1)).unwrap_or(0));
            }
        }
    }

    fn next_line(&mut self) -> Option<String> {
        let input = self.input;
        if self.input_pos >= input.len() {
            return None;
        }
        let start = self.input_pos;
        let mut end = start;
        while end < input.len() && input[end] != b'\n' {
            end = end.saturating_add(1);
        }
        self.input_pos = end.saturating_add(1);
        let mut line = &input[start..end];
        if line.last() == Some(&b'\r') {
            line = &line[..line.len().saturating_sub(1)];
        }
        Some(String::from_utf8_lossy(line).trim().to_owned())
    }

    pub fn builtin(&mut self, id: FunctionId, args: &[u64]) -> Result<Option<u64>, VmError> {
        let Some((_, kind)) = self
            .program
            .builtins
            .iter()
            .find(|(builtin, _)| *builtin == id)
        else {
            return Ok(None);
        };
        match kind {
            BuiltinFunction::Print => {
                let address = args.first().copied().unwrap_or(0);
                let bytes = self.memory.c_string(address)?;
                self.output.extend_from_slice(&bytes);
                if bytes.last() != Some(&b'\n') {
                    self.output.push(b'\n');
                }
            }
            BuiltinFunction::PrintI64 => {
                let value = args.first().copied().unwrap_or(0);
                let text = value.cast_signed().to_string();
                self.output.extend_from_slice(text.as_bytes());
                self.output.push(b'\n');
            }
            BuiltinFunction::Len => {
                let address = args.first().copied().unwrap_or(0);
                let value = self.memory.load(address.saturating_add(8))?;
                return Ok(Some(value));
            }
            BuiltinFunction::PrintBool
            | BuiltinFunction::Strlen
            | BuiltinFunction::Strcmp
            | BuiltinFunction::AbsI64
            | BuiltinFunction::MinI64
            | BuiltinFunction::MaxI64
            | BuiltinFunction::ReadI64
            | BuiltinFunction::MemAlloc
            | BuiltinFunction::MemFree
            | BuiltinFunction::MemCopy
            | BuiltinFunction::MemSet
            | BuiltinFunction::MemReadU8
            | BuiltinFunction::MemWriteU8
            | BuiltinFunction::MemReadI64
            | BuiltinFunction::MemWriteI64
            | BuiltinFunction::MemFindHeaderEnd
            | BuiltinFunction::StrConcat
            | BuiltinFunction::I64ToString
            | BuiltinFunction::DllOpen
            | BuiltinFunction::DllSym
            | BuiltinFunction::CCall
            | BuiltinFunction::ThreadSpawn
            | BuiltinFunction::ThreadJoin
            | BuiltinFunction::FuncAddr
            | BuiltinFunction::AtomicLoad
            | BuiltinFunction::AtomicStore
            | BuiltinFunction::AtomicAdd
            | BuiltinFunction::AtomicCas
            | BuiltinFunction::AtomicFence
            | BuiltinFunction::Assert => {
                return crate::stdlib::builtin(self, *kind, args).map(Some);
            }
            BuiltinFunction::NetTcpListen
            | BuiltinFunction::NetTcpAccept
            | BuiltinFunction::NetTcpConnect
            | BuiltinFunction::NetSend
            | BuiltinFunction::NetRecv
            | BuiltinFunction::NetClose
            | BuiltinFunction::NetUdpBind
            | BuiltinFunction::NetLocalPort
            | BuiltinFunction::NetUdpSendTo
            | BuiltinFunction::NetUdpRecvFrom
            | BuiltinFunction::NetSetNonblocking
            | BuiltinFunction::NetIocpCreate
            | BuiltinFunction::NetIocpAssociate
            | BuiltinFunction::NetIocpRecv
            | BuiltinFunction::NetIocpSend
            | BuiltinFunction::NetIocpWait => {
                return crate::net::builtin(self, *kind, args).map(Some);
            }
            BuiltinFunction::FileOpen
            | BuiltinFunction::FileRead
            | BuiltinFunction::FileWrite
            | BuiltinFunction::FileClose
            | BuiltinFunction::FileSize
            | BuiltinFunction::FileExists
            | BuiltinFunction::FileRemove
            | BuiltinFunction::ReadFile
            | BuiltinFunction::WriteFile
            | BuiltinFunction::AppendFile => {
                return crate::file_io::builtin(self, *kind, args).map(Some);
            }
        }
        Ok(Some(0))
    }

    pub fn global(&self, id: GlobalId) -> Result<u64, VmError> {
        self.globals
            .iter()
            .find(|(global, _)| *global == id)
            .map(|(_, address)| *address)
            .ok_or_else(|| VmError::new("unknown global"))
    }
}

pub fn reg(regs: &[u64], reg: MirVReg) -> Result<u64, VmError> {
    regs.get(reg.index())
        .copied()
        .ok_or_else(|| VmError::new("vreg is out of range"))
}

pub fn set(regs: &mut [u64], reg: MirVReg, value: u64) -> Result<(), VmError> {
    let Some(slot) = regs.get_mut(reg.index()) else {
        return Err(VmError::new("vreg is out of range"));
    };
    *slot = value;
    Ok(())
}

pub fn reg_type(function: &MirFunction, reg: MirVReg) -> Ty {
    function
        .vregs
        .get(reg.index())
        .map_or(Ty::Any, |info| info.ty.clone())
}

pub fn binary(op: BinaryOp, left: u64, right: u64) -> Result<u64, VmError> {
    let signed_left = left.cast_signed();
    let signed_right = right.cast_signed();
    let value = match op {
        BinaryOp::Add => left.wrapping_add(right),
        BinaryOp::Subtract => left.wrapping_sub(right),
        BinaryOp::Multiply => left.wrapping_mul(right),
        BinaryOp::Divide => {
            if right == 0 {
                return Err(VmError::new("division by zero"));
            }
            signed_left.wrapping_div(signed_right).cast_unsigned()
        }
        BinaryOp::Remainder => {
            if right == 0 {
                return Err(VmError::new("division by zero"));
            }
            signed_left.wrapping_rem(signed_right).cast_unsigned()
        }
        BinaryOp::BitAnd => left & right,
        BinaryOp::BitOr => left | right,
        BinaryOp::BitXor => left ^ right,
        BinaryOp::ShiftLeft => left.wrapping_shl((right & 63) as u32),
        BinaryOp::ShiftRight => signed_left
            .wrapping_shr((right & 63) as u32)
            .cast_unsigned(),
        BinaryOp::Equal => u64::from(left == right),
        BinaryOp::NotEqual => u64::from(left != right),
        BinaryOp::Less => u64::from(signed_left < signed_right),
        BinaryOp::LessEqual => u64::from(signed_left <= signed_right),
        BinaryOp::Greater => u64::from(signed_left > signed_right),
        BinaryOp::GreaterEqual => u64::from(signed_left >= signed_right),
        BinaryOp::LogicalAnd => u64::from(left != 0 && right != 0),
        BinaryOp::LogicalOr => u64::from(left != 0 || right != 0),
    };
    Ok(value)
}

pub fn unary(op: UnaryOp, value: u64) -> u64 {
    match op {
        UnaryOp::Negate => value.cast_signed().wrapping_neg().cast_unsigned(),
        UnaryOp::Not => u64::from(value == 0),
        UnaryOp::BitNot => !value,
        UnaryOp::Reference | UnaryOp::MutableReference | UnaryOp::Dereference => value,
    }
}

pub fn cast(value: u64, source: &Ty, target: &Ty) -> u64 {
    if source.is_float() && target.is_float() {
        return value;
    }
    if source.is_float() {
        let float = f64::from_bits(value);
        if matches!(target, Ty::Bool) {
            return u64::from(!float.is_nan() && float != 0.0);
        }
        return narrow(truncate_float(float), target);
    }
    if target.is_float() {
        return int_to_float(value, is_signed(source)).to_bits();
    }
    if matches!(target, Ty::Bool) {
        return u64::from(value != 0);
    }
    narrow(value, target)
}

fn narrow(value: u64, target: &Ty) -> u64 {
    let Some(bits) = int_bits(target) else {
        return value;
    };
    if bits >= 64 {
        return value;
    }
    let masked = value & (1_u64 << bits).wrapping_sub(1);
    if is_signed(target) {
        let shift = 64 - bits;
        ((masked << shift).cast_signed() >> shift).cast_unsigned()
    } else {
        masked
    }
}

fn is_signed(ty: &Ty) -> bool {
    matches!(ty, Ty::Int(kind) if kind.is_signed())
}

fn int_bits(ty: &Ty) -> Option<u32> {
    match ty {
        Ty::Int(kind) => Some(kind.bits()),
        Ty::Bool => Some(1),
        _ => None,
    }
}
