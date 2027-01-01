use bpc_hir::FunctionId;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ParamInfo {
    pub name: String,
    pub vreg: usize,
    pub ty: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FunctionInfo {
    pub id: FunctionId,
    pub name: String,
    pub entry: usize,
    pub params: Vec<ParamInfo>,
    pub vreg_types: Vec<String>,
    pub blocks: Vec<Vec<u32>>,
    pub columns: Vec<Vec<u32>>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Position {
    pub slot: usize,
    pub line: u32,
    pub column: u32,
    pub block: usize,
    pub instr: usize,
}

impl Position {
    pub const NONE: Self = Self {
        slot: usize::MAX,
        line: 0,
        column: 0,
        block: 0,
        instr: 0,
    };

    pub fn is_known(self) -> bool {
        self.slot != usize::MAX
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct DebugInfo {
    pub file: String,
    pub lines: Vec<String>,
    pub functions: Vec<FunctionInfo>,
}

impl DebugInfo {
    pub fn function(&self, id: FunctionId) -> Option<&FunctionInfo> {
        self.functions.iter().find(|function| function.id == id)
    }

    pub fn function_index(&self, id: FunctionId) -> Option<usize> {
        self.functions
            .iter()
            .position(|function| function.id == id)
    }

    pub fn line_at(&self, id: FunctionId, block: usize, instr: usize) -> u32 {
        self.function_index(id)
            .map_or(0, |slot| self.line_at_slot(slot, block, instr))
    }

    pub fn line_at_slot(&self, slot: usize, block: usize, instr: usize) -> u32 {
        self.functions
            .get(slot)
            .and_then(|function| function.blocks.get(block))
            .and_then(|lines| lines.get(instr))
            .copied()
            .unwrap_or(0)
    }

    pub fn column_at_slot(&self, slot: usize, block: usize, instr: usize) -> u32 {
        self.functions
            .get(slot)
            .and_then(|function| function.columns.get(block))
            .and_then(|columns| columns.get(instr))
            .copied()
            .unwrap_or(0)
    }

    pub fn resolve(&self, position: Position) -> Position {
        if !position.is_known() {
            return position;
        }
        Position {
            slot: position.slot,
            line: self.line_at_slot(position.slot, position.block, position.instr),
            column: self.column_at_slot(position.slot, position.block, position.instr),
            block: position.block,
            instr: position.instr,
        }
    }

    pub fn describe_error(&self, position: Position, message: &str) -> String {
        if !position.is_known() {
            return message.to_owned();
        }
        let resolved = self.resolve(position);
        let name = self
            .functions
            .get(resolved.slot)
            .map_or("<unknown>", |function| function.name.as_str());
        if resolved.line == 0 {
            return format!(
                "runtime error in {name} (mir block {}, instr {}): {message}",
                resolved.block, resolved.instr
            );
        }
        format!(
            "runtime error at {}:{}:{} in {name} (mir block {}, instr {}): {message}",
            self.file, resolved.line, resolved.column, resolved.block, resolved.instr
        )
    }

    pub fn source_line(&self, line: u32) -> Option<&str> {
        let zero = line.checked_sub(1)?;
        let index = usize::try_from(zero).ok()?;
        self.lines.get(index).map(String::as_str)
    }

    pub fn has_line(&self, line: u32) -> bool {
        self.functions
            .iter()
            .any(|function| function.blocks.iter().any(|block| block.contains(&line)))
    }

    pub fn type_name(&self, id: FunctionId, vreg: usize) -> String {
        self.function(id)
            .and_then(|function| function.vreg_types.get(vreg))
            .cloned()
            .unwrap_or_else(|| "Any".to_owned())
    }
}
