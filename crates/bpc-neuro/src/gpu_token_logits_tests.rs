use super::GpuTokenLogits;

#[test]
fn gpu_logits_match_weight_sums_when_available() {
    let neurons = 8_usize;
    let vocab = 16_usize;
    let mut weights = vec![0_i8; neurons * vocab];
    for (index, slot) in weights.iter_mut().enumerate() {
        *slot = i8::try_from((index % 11) as i32 - 5).unwrap_or(0);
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
