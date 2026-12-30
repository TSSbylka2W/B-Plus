struct LogitsConfig {
  count: u32,
  neurons: u32,
  vocab: u32,
  layers: u32,
};

@group(0) @binding(0) var<uniform> cfg: LogitsConfig;
@group(0) @binding(1) var<storage, read> weights: array<u32>;
@group(0) @binding(2) var<storage, read> contexts: array<u32>;
@group(0) @binding(3) var<storage, read_write> output_logits: array<i32>;

@compute @workgroup_size(64)
fn snn_logits(@builtin(global_invocation_id) gid: vec3<u32>) {
  let idx = gid.x;
  if (idx >= cfg.vocab) {
    return;
  }
  let row_words = (cfg.vocab + 3u) / 4u;
  let layer_words = cfg.neurons * row_words;
  var total = 0;
  for (var layer: u32 = 0u; layer < cfg.layers; layer = layer + 1u) {
    for (var i: u32 = 0u; i < cfg.count; i = i + 1u) {
      let pre = contexts[i];
      if (pre < cfg.neurons) {
        let word = weights[layer * layer_words + pre * row_words + idx / 4u];
        let shift = (idx & 3u) * 8u;
        let raw = (word >> shift) & 255u;
        var signed = i32(raw);
        if (raw >= 128u) {
          signed = signed - 256;
        }
        total = total + signed;
      }
    }
  }
  output_logits[idx] = total;
}
