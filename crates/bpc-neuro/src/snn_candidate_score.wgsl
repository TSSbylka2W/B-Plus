struct ScoreConfig {
  count: u32,
  neurons: u32,
  vocab: u32,
  layers: u32,
};

@group(0) @binding(0) var<uniform> cfg: ScoreConfig;
@group(0) @binding(1) var<storage, read> weights: array<u32>;
@group(0) @binding(2) var<storage, read> tokens: array<u32>;
@group(0) @binding(3) var<storage, read> offsets: array<u32>;
@group(0) @binding(4) var<storage, read_write> scores: array<i32>;

@compute @workgroup_size(64)
fn snn_candidate_score(@builtin(global_invocation_id) gid: vec3<u32>) {
  let candidate = gid.x;
  if (candidate >= cfg.count) {
    return;
  }
  let begin = offsets[candidate];
  let end = offsets[candidate + 1u];
  if (end <= begin + 1u) {
    scores[candidate] = 0;
    return;
  }
  let len = end - begin;
  let row_words = (cfg.vocab + 3u) / 4u;
  var total: i32 = 0;
  for (var i: u32 = 1u; i < len; i = i + 1u) {
    let post = tokens[begin + i] % cfg.neurons;
    let start = select(0u, i - 512u, i > 512u);
    let word_offset = post >> 2u;
    let shift = (post & 3u) * 8u;
    var local: i32 = 0;
    for (var j: u32 = start; j < i; j = j + 1u) {
      let pre = (tokens[begin + j] + j) % cfg.neurons;
      let base = pre * row_words + word_offset;
      for (var layer: u32 = 0u; layer < cfg.layers; layer = layer + 1u) {
        let word = weights[layer * cfg.neurons * row_words + base];
        let raw = (word >> shift) & 255u;
        var signed = i32(raw);
        if (raw >= 128u) {
          signed = signed - 256;
        }
        local = local + signed;
      }
    }
    total = total + local * 4;
  }
  scores[candidate] = total;
}
