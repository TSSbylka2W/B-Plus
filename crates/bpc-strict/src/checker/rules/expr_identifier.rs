use super::Rules;
use super::domain::{ResourceState, State};
use bpc_resolver::DefId;

impl Rules<'_> {
    pub(super) fn check_identifier_resource(
        &mut self,
        id: DefId,
        state: &State,
        span: bpc_diagnostics::ByteSpan,
    ) {
        match state.resources.get(&id) {
            Some(ResourceState::Released) => {
                let name = self.def_name(id);
                self.report(
                    "E0413",
                    format!("resource `{name}` is used after it was released"),
                    span,
                    "remove the use or keep the resource open until its last use",
                );
            }
            Some(ResourceState::Moved) => {
                let name = self.def_name(id);
                self.report(
                    "E0413",
                    format!("resource `{name}` is used after ownership was transferred"),
                    span,
                    "use the new owner or acquire a fresh resource",
                );
            }
            _ => {}
        }
    }
}
