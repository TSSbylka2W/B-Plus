use crate::brain_model::BrainModel;
use crate::u32_to_usize;

pub const CONTEXT_TOKEN_LIMIT: usize = 512;

impl BrainModel {
    pub fn response_layers(&self) -> Vec<usize> {
        let layers = self.shape.layers;
        if layers == 0 {
            return Vec::new();
        }
        if layers < 4 {
            return (0..layers).collect();
        }
        let mut out = Vec::with_capacity(4);
        for numerator in [1_usize, 2, 3, 4] {
            let index = layers
                .saturating_mul(numerator)
                .checked_div(4)
                .unwrap_or(4)
                .saturating_sub(1)
                .min(layers.saturating_sub(1));
            if !out.contains(&index) {
                out.push(index);
            }
        }
        out
    }

    pub fn transition_score(&self, context_tokens: &[u32], token: u32) -> i32 {
        let n = self.shape.neurons;
        if n == 0 || context_tokens.is_empty() {
            return 0;
        }
        let layers = self.response_layers();
        let start = context_tokens.len().saturating_sub(CONTEXT_TOKEN_LIMIT);
        let post = u32_to_usize(token) % n;
        let mut score = 0_i32;
        for layer in layers {
            let base = layer
                .saturating_mul(n)
                .saturating_mul(n);
            for (offset, &context) in context_tokens.iter().enumerate().skip(start) {
                let pre = (u32_to_usize(context).wrapping_add(offset)) % n;
                let index = base
                    .saturating_add(pre.saturating_mul(n))
                    .saturating_add(post);
                let weight = self.weights.get(index).copied().unwrap_or(0);
                score = score.saturating_add(i32::from(weight));
            }
        }
        score
    }
}

#[cfg(test)]
mod tests {
    use crate::brain_model::{BrainModel, BrainShape};

    #[test]
    fn response_layers_cover_quarter_slices() {
        let Ok(shape) = BrainShape::new(8, 64) else {
            return;
        };
        let Ok(model) = BrainModel::new(shape) else {
            return;
        };
        assert_eq!(model.response_layers(), vec![15, 31, 47, 63]);
        let long: Vec<u32> = (0..40).collect();
        let short = &long[32..];
        let _ = model.transition_score(&long, 3);
        let _ = model.transition_score(short, 3);
    }

    #[test]
    fn response_layers_small_models_use_all_layers() {
        let Ok(shape) = BrainShape::new(4, 2) else {
            return;
        };
        let Ok(model) = BrainModel::new(shape) else {
            return;
        };
        assert_eq!(model.response_layers(), vec![0, 1]);
    }
}
