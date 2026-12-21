use crate::emit_fn::FnEmitter;
use crate::error::LlvmError;
use crate::support::{DOUBLE, I64, PTR, VOID};
use bpc_mir::{MirConst, MirVReg, Range};
use std::fmt::Write as _;

impl FnEmitter<'_> {
    pub fn coerce(&mut self, value: String, from: &'static str, to: &'static str) -> String {
        if from == to || from == VOID || to == VOID {
            return value;
        }
        if from == PTR && to == DOUBLE {
            let integer = self.coerce(value, PTR, I64);
            return self.coerce(integer, I64, DOUBLE);
        }
        if from == DOUBLE && to == PTR {
            let integer = self.coerce(value, DOUBLE, I64);
            return self.coerce(integer, I64, PTR);
        }
        let operation = match (from, to) {
            (PTR, I64) => format!("ptrtoint ptr {value} to i64"),
            (I64, PTR) => format!("inttoptr i64 {value} to ptr"),
            (DOUBLE, I64) => format!("fptosi double {value} to i64"),
            (I64, DOUBLE) => format!("sitofp i64 {value} to double"),
            _ => return value,
        };
        let result = self.fresh();
        self.push(format!("  {result} = {operation}"));
        result
    }

    pub fn load_i64(&mut self, reg: MirVReg) -> String {
        let value = self.load_reg(reg);
        let ty = self.vtype(reg);
        self.coerce(value, ty, I64)
    }

    pub fn load_ptr(&mut self, reg: MirVReg) -> String {
        let value = self.load_reg(reg);
        let ty = self.vtype(reg);
        self.coerce(value, ty, PTR)
    }

    pub fn load_double(&mut self, reg: MirVReg) -> String {
        let value = self.load_reg(reg);
        let ty = self.vtype(reg);
        self.coerce(value, ty, DOUBLE)
    }

    pub fn nonneg(&self, block: usize, position: usize, reg: MirVReg) -> bool {
        self.range_at(block, position, reg)
            .is_some_and(|range| range.lo >= 0)
    }

    pub fn range_at(&self, block: usize, position: usize, reg: MirVReg) -> Option<Range> {
        self.analysis
            .position_ranges
            .get(block)
            .and_then(|row| row.get(position))
            .and_then(|values| values.get(reg.index()))
            .copied()
    }

    pub fn dest_range_meta(&mut self, reg: MirVReg) -> String {
        if self.vtype(reg) != I64 {
            return String::new();
        }
        let fact = self
            .facts
            .get(self.current_block)
            .and_then(|row| row.get(self.current_pos))
            .and_then(|facts| facts.range);
        let range = fact.or_else(|| {
            self.analysis
                .single_range
                .get(reg.index())
                .copied()
                .flatten()
        });
        let Some(range) = range else {
            return String::new();
        };
        let Some(id) = self.module.range_node(range) else {
            return String::new();
        };
        format!(", !range !{id}")
    }

    fn ensure_scope(&mut self, origin: usize) -> usize {
        if let Some(id) = self.origin_scopes.get(origin).copied().flatten() {
            return id;
        }
        let id = self.module.scope_node();
        if let Some(entry) = self.origin_scopes.get_mut(origin) {
            *entry = Some(id);
        }
        id
    }

    pub fn alias_metadata(&mut self, address: MirVReg) -> String {
        let Some(origin) = self
            .analysis
            .origin_of
            .get(address.index())
            .copied()
            .flatten()
        else {
            return String::new();
        };
        let count = self.analysis.origins.len();
        if origin >= count {
            return String::new();
        }
        let scope = self.ensure_scope(origin);
        let alias_list = if let Some(id) = self.origin_alias_lists.get(origin).copied().flatten() {
            id
        } else {
            let id = self.module.meta_list(&[scope]);
            if let Some(entry) = self.origin_alias_lists.get_mut(origin) {
                *entry = Some(id);
            }
            id
        };
        let noalias_list = match self
            .origin_noalias_lists
            .get(origin)
            .copied()
            .unwrap_or(crate::emit_fn::NoAliasList::Uncomputed)
        {
            crate::emit_fn::NoAliasList::List(id) => Some(id),
            crate::emit_fn::NoAliasList::Empty => None,
            crate::emit_fn::NoAliasList::Uncomputed => {
                let shared: Vec<bool> = self
                    .analysis
                    .origins
                    .iter()
                    .map(|item| item.shared)
                    .collect();
                let this_shared = shared.get(origin).copied().unwrap_or(false);
                let mut ids = Vec::new();
                for other in 0..count {
                    if other == origin {
                        continue;
                    }
                    if this_shared && shared.get(other).copied().unwrap_or(false) {
                        continue;
                    }
                    ids.push(self.ensure_scope(other));
                }
                let list = if ids.is_empty() {
                    None
                } else {
                    Some(self.module.meta_list(&ids))
                };
                if let Some(entry) = self.origin_noalias_lists.get_mut(origin) {
                    *entry = list.map_or(
                        crate::emit_fn::NoAliasList::Empty,
                        crate::emit_fn::NoAliasList::List,
                    );
                }
                list
            }
        };
        let mut metadata = format!(", !alias.scope !{alias_list}");
        if let Some(list) = noalias_list {
            let _ = write!(metadata, ", !noalias !{list}");
        }
        metadata
    }

    pub fn const_value(&mut self, dest: MirVReg, value: &MirConst) -> Result<String, LlvmError> {
        let ty = self.vtype(dest);
        match value {
            MirConst::Int(bits) => Ok(self.int_value(ty, bits.cast_signed())),
            MirConst::Float(text) => {
                let parsed = text
                    .parse::<f64>()
                    .map_err(|_| LlvmError::new(format!("invalid float literal `{text}`")))?;
                let bits = parsed.to_bits();
                if ty == DOUBLE {
                    return Ok(format!("0x{bits:016X}"));
                }
                Ok(self.int_value(ty, bits.cast_signed()))
            }
            MirConst::Null => Ok(match ty {
                PTR => "null".to_owned(),
                DOUBLE => "0.000000e+00".to_owned(),
                _ => "0".to_owned(),
            }),
            MirConst::String(text)
            | MirConst::Char(text)
            | MirConst::Byte(text)
            | MirConst::ByteString(text) => {
                let decoded = crate::support::decode_text(text);
                let name = self.module.intern_string(&decoded);
                if ty == PTR {
                    return Ok(name);
                }
                let integer = self.fresh();
                self.push(format!("  {integer} = ptrtoint ptr {name} to i64"));
                if ty == I64 {
                    return Ok(integer);
                }
                Ok(self.coerce(integer, I64, ty))
            }
        }
    }

    fn int_value(&mut self, ty: &'static str, signed: i64) -> String {
        if ty == PTR {
            if signed == 0 {
                return "null".to_owned();
            }
            let result = self.fresh();
            self.push(format!("  {result} = inttoptr i64 {signed} to ptr"));
            return result;
        }
        if ty == DOUBLE {
            let result = self.fresh();
            self.push(format!("  {result} = sitofp i64 {signed} to double"));
            return result;
        }
        format!("{signed}")
    }

    pub fn load_reg(&mut self, reg: MirVReg) -> String {
        if self.ssa.promoted[reg.index()] {
            let name = self
                .ssa
                .use_name(self.current_block, self.current_pos, reg.index())
                .unwrap_or("poison");
            return self.resolve_value(name);
        }
        if !self.ssa.storage.get(reg.index()).copied().unwrap_or(true) {
            return "poison".to_owned();
        }
        let ty = self.vtype(reg);
        let value = self.fresh();
        self.push(format!(
            "  {value} = load {ty}, ptr %v{}, align 8",
            reg.index()
        ));
        value
    }
}
