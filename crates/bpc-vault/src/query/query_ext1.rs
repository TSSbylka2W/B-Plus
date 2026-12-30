use super::{QueryOptions, Slice, VaultRef, query_ref, fallback_briefing};
pub fn query(vault: &crate::model::Vault, raw_query: &str, options: QueryOptions) -> Slice {
    let bytes = vault.to_bytes();
    match VaultRef::parse(&bytes) {
        Ok(view) => {
            let slice = query_ref(&view, raw_query, options);
            if slice.selected.is_empty() {
                fallback_briefing(vault, raw_query)
            } else {
                slice
            }
        }
        Err(error) => Slice {
            text: format!("vault index error: {error}\n"),
            selected: Vec::new(),
            used_tokens: 0,
            truncated: false,
        },
    }
}
