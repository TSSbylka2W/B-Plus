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

    pub fn line_at(&self, id: FunctionId, block: usize, instr: usize) -> u32 {
        self.function(id)
            .and_then(|function| function.blocks.get(block))
            .and_then(|lines| lines.get(instr))
            .copied()
            .unwrap_or(0)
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
