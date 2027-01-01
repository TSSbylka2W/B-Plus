use crate::gpu_snn_types::AXES;
use crate::spiking_attention::AttentionState;

impl AttentionState {
    #[must_use]
    pub fn row(&self, batch_index: usize) -> Self {
        let dim = self.dim;
        let row_len = AXES.saturating_mul(dim);
        let start = batch_index.saturating_mul(row_len);
        let end = start.saturating_add(row_len).min(self.kv.len());
        let kv = self
            .kv
            .get(start..end)
            .map_or_else(|| vec![0_u32; row_len], |slice| slice.to_vec());
        let norm_start = batch_index.saturating_mul(AXES);
        let norm_end = norm_start.saturating_add(AXES).min(self.norm.len());
        let norm = self
            .norm
            .get(norm_start..norm_end)
            .map_or_else(|| vec![0_u32; AXES], |slice| slice.to_vec());
        Self {
            batch: 1,
            dim,
            kv,
            norm,
        }
    }
}
