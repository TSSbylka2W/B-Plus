use bpc_diagnostics::ByteSpan;
use bpc_hir::FunctionId;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MirDebugFunction {
    pub id: FunctionId,
    pub name: String,
    pub blocks: Vec<Vec<ByteSpan>>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct MirDebugMap {
    pub functions: Vec<MirDebugFunction>,
}

impl MirDebugMap {
    pub fn function(&self, id: FunctionId) -> Option<&MirDebugFunction> {
        self.functions.iter().find(|function| function.id == id)
    }

    pub fn span_at(&self, id: FunctionId, block: usize, instr: usize) -> ByteSpan {
        self.function(id)
            .and_then(|function| function.blocks.get(block))
            .and_then(|spans| spans.get(instr))
            .copied()
            .unwrap_or_else(|| ByteSpan::saturating_new(0, 0))
    }
}
