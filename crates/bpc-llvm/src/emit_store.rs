use crate::emit_fn::FnEmitter;
use crate::support::I64;
use bpc_mir::MirVReg;

impl FnEmitter<'_> {
    pub fn emit_phis(&mut self, block: usize) {
        let phis = self.ssa.phis.get(block).cloned().unwrap_or_default();
        for phi in phis {
            let ty = self.analysis.vtypes.get(phi.var).copied().unwrap_or(I64);
            let preds = self.ssa.preds.get(block).cloned().unwrap_or_default();
            let mut incoming = Vec::with_capacity(preds.len());
            for pred in preds {
                let value = self
                    .ssa
                    .exit
                    .get(pred)
                    .and_then(|row| row.get(phi.var))
                    .and_then(Option::as_deref)
                    .unwrap_or("poison");
                let value = self.resolve_value(value);
                incoming.push(format!("[ {value}, %__exit_{pred}__ ]"));
            }
            if incoming.is_empty() {
                self.push(format!("  {} = freeze {ty} poison", phi.name));
            } else {
                self.push(format!("  {} = phi {ty} {}", phi.name, incoming.join(", ")));
            }
        }
    }

    fn emit_promoted(&mut self, reg: MirVReg, value: &str) {
        let Some(def) = self
            .ssa
            .def_name(self.current_block, self.current_pos)
            .map(str::to_owned)
        else {
            return;
        };
        let fresh = value
            .strip_prefix("%t")
            .and_then(|rest| rest.parse::<usize>().ok())
            .is_some_and(|id| id >= self.instr_temp_start);
        if fresh {
            let prefix = format!("  {value} = ");
            if let Some(index) = self
                .lines
                .iter()
                .rposition(|line| line.starts_with(&prefix))
            {
                let renamed = format!("  {def} = {}", &self.lines[index][prefix.len()..]);
                if let Some(flag) = zext_flag(&renamed) {
                    self.bool_cond.insert(def, flag);
                }
                self.lines[index] = renamed;
                return;
            }
        }
        let target = self.resolve_value(value);
        if let Some(flag) = self.bool_cond.get(value).cloned() {
            self.bool_cond.entry(target.clone()).or_insert(flag);
        }
        if target != "poison" {
            self.value_alias.insert(def, target);
            return;
        }
        let ty = self.vtype(reg);
        self.push(format!("  {def} = freeze {ty} {value}"));
    }

    pub fn rewrite_aliases(&mut self) {
        if self.value_alias.is_empty() {
            return;
        }
        let resolved: std::collections::HashMap<String, String> = self
            .value_alias
            .keys()
            .map(|key| (key.clone(), self.resolve_value(key)))
            .collect();
        for line in &mut self.lines {
            if line.contains('%') {
                *line = replace_aliases(line, &resolved);
            }
        }
    }

    pub fn remove_unused_zext(&mut self) {
        let mut counts: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
        for line in &self.lines {
            count_tokens(line, &mut counts);
        }
        let lines = std::mem::take(&mut self.lines);
        self.lines = lines
            .into_iter()
            .filter(|line| {
                let Some(def) = zext_def(line) else {
                    return true;
                };
                counts.get(&def).copied().unwrap_or(0) > 1
            })
            .collect();
    }

    pub fn resolve_value(&self, value: &str) -> String {
        let mut current = value;
        for _ in 0..64 {
            let Some(next) = self.value_alias.get(current) else {
                break;
            };
            if next == current {
                break;
            }
            current = next;
        }
        current.to_owned()
    }

    pub fn bool_flag(&mut self, condition: MirVReg) -> String {
        let raw = self.load_i64(condition);
        let value = self.resolve_value(&raw);
        if let Some(flag) = self.bool_cond.get(&value) {
            return flag.clone();
        }
        let flag = self.fresh();
        self.push(format!("  {flag} = icmp ne i64 {value}, 0"));
        flag
    }

    pub fn store_reg(&mut self, reg: MirVReg, value: &str) {
        if self.ssa.promoted[reg.index()] {
            self.emit_promoted(reg, value);
            return;
        }
        let ty = self.vtype(reg);
        self.push(format!(
            "  store {ty} {value}, ptr %v{}, align 8",
            reg.index()
        ));
    }

    pub fn store_reg_typed(&mut self, reg: MirVReg, value: String, from: &'static str) {
        let to = self.vtype(reg);
        let converted = self.coerce(value, from, to);
        self.store_reg(reg, &converted);
    }
}

fn count_tokens(line: &str, counts: &mut std::collections::HashMap<String, usize>) {
    let mut chars = line.char_indices().peekable();
    while let Some((start, ch)) = chars.next() {
        if ch != '%' {
            continue;
        }
        let mut end = start + ch.len_utf8();
        while let Some(&(index, next)) = chars.peek() {
            if next.is_ascii_alphanumeric() || matches!(next, '_' | '.' | '$') {
                end = index + next.len_utf8();
                chars.next();
            } else {
                break;
            }
        }
        *counts.entry(line[start..end].to_owned()).or_insert(0) += 1;
    }
}

fn zext_def(line: &str) -> Option<String> {
    let trimmed = line.trim_start();
    let (def, rest) = trimmed.split_once(" = ")?;
    if !def.starts_with('%') {
        return None;
    }
    rest.strip_prefix("zext i1 ")?.strip_suffix(" to i64")?;
    Some(def.to_owned())
}

fn replace_aliases(line: &str, aliases: &std::collections::HashMap<String, String>) -> String {
    let mut output = String::with_capacity(line.len());
    let mut chars = line.char_indices().peekable();
    while let Some((start, ch)) = chars.next() {
        if ch != '%' {
            output.push(ch);
            continue;
        }
        let mut end = start + ch.len_utf8();
        while let Some(&(index, next)) = chars.peek() {
            if next.is_ascii_alphanumeric() || matches!(next, '_' | '.' | '$') {
                end = index + next.len_utf8();
                chars.next();
            } else {
                break;
            }
        }
        let token = &line[start..end];
        output.push_str(aliases.get(token).map_or(token, String::as_str));
    }
    output
}

fn zext_flag(line: &str) -> Option<String> {
    let (_, rhs) = line.split_once(" = zext i1 ")?;
    let flag = rhs.strip_suffix(" to i64")?.trim();
    if flag.starts_with('%') {
        Some(flag.to_owned())
    } else {
        None
    }
}
