use super::{QueryOptions, Slice, fallback_briefing, query_ref};
pub fn query(vault: &crate::model::Vault, raw_query: &str, options: QueryOptions) -> Slice {
    vault.with_ref_view(|view| {
        let slice = query_ref(view, raw_query, options);
        if slice.selected.is_empty() {
            fallback_briefing(vault, raw_query)
        } else {
            slice
        }
    })
}
