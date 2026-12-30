struct Config {
  neurons: u32,
  batch: u32,
  ticks: u32,
  target_low: u32,
  target_high: u32,
  tick: u32,
  pad0: u32,
  pad1: u32,
};

@group(0) @binding(0) var<uniform> cfg: Config;
@group(0) @binding(1) var<storage, read> in_state: array<u32>;
@group(0) @binding(2) var<storage, read_write> out_state: array<u32>;
@group(0) @binding(3) var<storage, read> weights: array<i32>;
@group(0) @binding(4) var<storage, read> drive: array<i32>;
@group(0) @binding(5) var<storage, read> thresholds: array<i32>;
@group(0) @binding(6) var<storage, read_write> stats: array<atomic<u32>>;

const BRAID_WORDS: u32 = 56u;
const STATE_STRIDE: u32 = 59u;
const AXES: u32 = 7u;
const WORDS_PER_AXIS: u32 = 8u;
const REFRACTORY_TICKS: u32 = 12u;
const POTENTIAL_OFFSET: u32 = 56u;
const REFRACTORY_OFFSET: u32 = 57u;
const SPIKE_OFFSET: u32 = 58u;

@compute @workgroup_size(64)
fn snn_step(@builtin(global_invocation_id) gid: vec3<u32>) {
  let n = cfg.neurons;
  let total = cfg.batch * n;
  let idx = gid.x;
  if (idx >= total) {
    return;
  }
  let batch_idx = idx / n;
  let post = idx % n;
  let base = idx * STATE_STRIDE;
  var resonance_sum: i32 = 0;
  for (var pre: u32 = 0u; pre < n; pre = pre + 1u) {
    let pre_base = (batch_idx * n + pre) * STATE_STRIDE;
    var coinc: u32 = 0u;
    for (var w: u32 = 0u; w < BRAID_WORDS; w = w + 1u) {
      coinc = coinc + countOneBits(in_state[pre_base + w] & in_state[base + w]);
    }
    resonance_sum = resonance_sum + i32(coinc >> 3u) * weights[pre * n + post];
  }
  let old_pot = bitcast<i32>(in_state[base + POTENTIAL_OFFSET]);
  let old_ref = in_state[base + REFRACTORY_OFFSET];
  let leak = old_pot - old_pot / 4;
  var pot = clamp(leak + resonance_sum + drive[idx], -32768, 32767);
  var fired: u32 = 0u;
  var new_ref = old_ref;
  var stored_pot = pot;
  if (old_ref > 0u) {
    new_ref = old_ref - 1u;
  } else if (pot >= thresholds[post]) {
    fired = 1u;
    new_ref = REFRACTORY_TICKS;
    stored_pot = 0;
  }
  for (var w: u32 = 0u; w < BRAID_WORDS; w = w + 1u) {
    out_state[base + w] = in_state[base + w];
  }
  if (fired != 0u) {
    for (var axis: u32 = 0u; axis < AXES; axis = axis + 1u) {
      let bit = (cfg.tick * 29u + axis * 37u + post * 13u + batch_idx * 11u) & 255u;
      let word = axis * WORDS_PER_AXIS + (bit >> 5u);
      out_state[base + word] = in_state[base + word] | (1u << (bit & 31u));
    }
  }
  out_state[base + POTENTIAL_OFFSET] = bitcast<u32>(stored_pot);
  out_state[base + REFRACTORY_OFFSET] = new_ref;
  out_state[base + SPIKE_OFFSET] = fired;
  if (fired != 0u) {
    atomicAdd(&stats[cfg.tick + 1u], 1u);
  }
}
