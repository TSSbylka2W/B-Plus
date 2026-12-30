struct AttentionConfig {
  batch: u32,
  steps: u32,
  dim: u32,
  decay: u32,
  pad0: u32,
  pad1: u32,
  pad2: u32,
  pad3: u32,
};

@group(0) @binding(0) var<uniform> cfg: AttentionConfig;
@group(0) @binding(1) var<storage, read> events: array<u32>;
@group(0) @binding(2) var<storage, read_write> kv_state: array<u32>;
@group(0) @binding(3) var<storage, read_write> norm_state: array<u32>;

const AXES: u32 = 7u;
const QUANTUM: u32 = 64u;
const MASK_24: u32 = 0x00ffffffu;

fn hash_word(value_in: u32) -> u32 {
  var value = value_in;
  value = value ^ (value >> 16u);
  value = value * 0x7feb352du;
  value = value ^ (value >> 15u);
  value = value * 0x846ca68bu;
  return value ^ (value >> 16u);
}

fn key_hash(token: u32, step: u32, axis: u32) -> u32 {
  return hash_word(token ^ (step * 0x9e3779b9u) ^ (axis * 0x85ebca6bu));
}

fn value_hash(token: u32, step: u32, axis: u32) -> u32 {
  return hash_word(
    token ^ 0xa5a55a5au ^ (step * 0x27d4eb2du) ^ (axis * 0x165667b1u)
  );
}

fn sat_add(left: u32, right: u32) -> u32 {
  if (left > 0xffffffffu - right) {
    return 0xffffffffu;
  }
  return left + right;
}

fn decay_value(value: u32, decay: u32) -> u32 {
  let high = (value >> 8u) * decay;
  let low = ((value & 255u) * decay) >> 8u;
  return value - high - low;
}

@compute @workgroup_size(1)
fn snn_attention(@builtin(global_invocation_id) gid: vec3<u32>) {
  let batch_index = gid.x;
  if (batch_index >= cfg.batch) {
    return;
  }
  let dim = cfg.dim;
  let row = batch_index * cfg.steps;
  for (var step: u32 = 0u; step < cfg.steps; step = step + 1u) {
    let event = events[row + step];
    let axis = (event >> 24u) & 0x7u;
    let token = event & MASK_24;
    let key = key_hash(token, step, axis);
    let value = value_hash(token, step, axis);
    let base = (batch_index * AXES + axis) * dim;
    for (var channel: u32 = 0u; channel < dim; channel = channel + 1u) {
      let bit = channel & 31u;
      if (((key >> bit) & 1u) == 1u) {
        let existing = kv_state[base + channel];
        let decayed = decay_value(existing, cfg.decay);
        let value_bit = (value >> bit) & 1u;
        kv_state[base + channel] = sat_add(decayed, QUANTUM * (value_bit + 1u));
      }
    }
    let norm_index = batch_index * AXES + axis;
    norm_state[norm_index] = sat_add(norm_state[norm_index], 1u);
  }
}
