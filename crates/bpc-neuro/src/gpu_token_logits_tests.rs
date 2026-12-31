use super::GpuTokenLogits;

#[test]
fn gpu_logits_match_weight_sums_when_available() {
    let neurons = 8_usize;
    let vocab = 16_usize;
    let mut weights = vec![0_i8; neurons * vocab];
    for (index, slot) in weights.iter_mut().enumerate() {
        *slot = i8::try_from(i32::try_from(index % 11).unwrap_or(0) - 5).unwrap_or(0);
    }
    let Ok(gpu) = GpuTokenLogits::new(neurons, vocab, &weights) else {
        return;
    };
    let context = [1_u32, 2_u32, 3_u32];
    let values = gpu.logits(&context).expect("logits");
    assert_eq!(values.len(), vocab);
    for token in 0..vocab {
        let mut expected = 0_i64;
        for (offset, &item) in context.iter().enumerate() {
            let pre = (item as usize + offset) % neurons;
            expected += i64::from(weights[pre * vocab + token]);
        }
        assert_eq!(values[token], expected);
    }
}

#[test]
fn batch_rows_match_single_token_rows_when_available() {
    let neurons = 8_usize;
    let vocab = 16_usize;
    let mut weights = vec![0_i8; neurons * vocab];
    for (index, slot) in weights.iter_mut().enumerate() {
        *slot = i8::try_from(i32::try_from(index % 11).unwrap_or(0) - 5).unwrap_or(0);
    }
    let Ok(gpu) = GpuTokenLogits::new(neurons, vocab, &weights) else {
        return;
    };
    let tokens: Vec<u32> = (0..32_u32).map(|item| (item * 7) % 13).collect();
    let start = 5_usize;
    let batch = gpu.token_rows_batch(&tokens, start).expect("batch rows");
    assert_eq!(batch.len(), tokens.len());
    for (offset, &token) in tokens.iter().enumerate() {
        let single = gpu
            .token_logits(token, start.saturating_add(offset))
            .expect("single row");
        assert_eq!(batch[offset], single);
    }
}

#[test]
fn incremental_token_logits_match_windowed_prefix() {
    let neurons = 8_usize;
    let vocab = 16_usize;
    let mut weights = vec![0_i8; neurons * vocab];
    for (index, slot) in weights.iter_mut().enumerate() {
        *slot = i8::try_from(i32::try_from(index % 13).unwrap_or(0) - 6).unwrap_or(0);
    }
    let Ok(gpu) = GpuTokenLogits::new(neurons, vocab, &weights) else {
        return;
    };
    let tokens: Vec<u32> = (0..516_u32).map(|item| item.wrapping_mul(7) % 11).collect();
    let full = gpu.logits(&tokens).expect("full logits");
    let mut cache = vec![0_i64; vocab];
    for (position, &token) in tokens.iter().enumerate() {
        let add = gpu.token_logits(token, position).expect("token logits");
        for (slot, delta) in cache.iter_mut().zip(add) {
            *slot = slot.saturating_add(delta);
        }
        if position >= 512 {
            let expired = gpu
                .token_logits(tokens[position - 512], position - 512)
                .expect("expired logits");
            for (slot, delta) in cache.iter_mut().zip(expired) {
                *slot = slot.saturating_sub(delta);
            }
        }
    }
    assert_eq!(cache, full);
}
