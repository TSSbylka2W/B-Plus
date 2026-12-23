use crate::ids::{MirBlockId, MirVReg};
use crate::ir::MirFunction;
use crate::verify::Verifier;
use bpc_diagnostics::{ByteSpan, Diagnostic, Severity, Stage};

impl Verifier<'_> {
    pub(super) fn check_vreg(&mut self, function: &MirFunction, reg: MirVReg, count: usize) {
        if reg.index() >= count {
            self.error(
                "E0702",
                format!(
                    "function `{}` uses out-of-range vreg {}",
                    function.name,
                    reg.index()
                ),
            );
        }
    }

    pub(super) fn check_block(
        &mut self,
        function: &MirFunction,
        block: usize,
        target: MirBlockId,
        count: usize,
    ) {
        if target.index() >= count {
            self.error(
                "E0702",
                format!(
                    "block {block} in `{}` targets missing block {}",
                    function.name,
                    target.index()
                ),
            );
        }
    }

    pub(super) fn error(&mut self, code: &str, message: String) {
        let created = Diagnostic::try_new(code, Severity::Error, Stage::Mir, message);
        if let Ok(diagnostic) = created {
            self.errors.push(
                diagnostic
                    .with_file(self.file.to_owned())
                    .with_span(ByteSpan::saturating_new(0, 0)),
            );
        }
    }
}
