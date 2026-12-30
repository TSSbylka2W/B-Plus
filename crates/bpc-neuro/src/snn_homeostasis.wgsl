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
@group(0) @binding(1) var<storage, read> out_state: array<u32>;
@group(0) @binding(2) var<storage, read_write> thresholds: array<i32>;
@group(0) @binding(3) var<storage, read> stats: array<u32>;

const STATE_STRIDE: u32 = 59u;
const SPIKE_OFFSET: u32 = 58u;
const THRESHOLD_MIN: i32 = 4;
const THRESHOLD_MAX: i32 = 4096;

@compute @workgroup_size(1)
fn snn_homeostasis() {
  let n = cfg.neurons;
  let total_neurons = cfg.batch * n;
  let total_spikes = stats[cfg.tick + 1u];
  let low = (total_neurons * cfg.target_low) / 100u;
  let high = (total_neurons * cfg.target_high) / 100u;
  if (total_spikes >= low && total_spikes <= high) {
    return;
  }
  var up: i32 = 0;
  var down: i32 = 0;
  if (total_spikes > high) {
    up = 1;
  } else {
    down = 1;
  }
  for (var neuron: u32 = 0u; neuron < n; neuron = neuron + 1u) {
    var fired_count: u32 = 0u;
    for (var batch_idx: u32 = 0u; batch_idx < cfg.batch; batch_idx = batch_idx + 1u) {
      let idx = batch_idx * n + neuron;
      fired_count = fired_count + min(out_state[idx * STATE_STRIDE + SPIKE_OFFSET], 1u);
    }
    var threshold = thresholds[neuron];
    if (up != 0) {
      let bump = 1 + i32(fired_count) * 2;
      threshold = clamp(threshold + bump, THRESHOLD_MIN, THRESHOLD_MAX);
    } else {
      let drop = 1 + select(0, 1, fired_count == 0u);
      threshold = clamp(threshold - drop, THRESHOLD_MIN, THRESHOLD_MAX);
    }
    thresholds[neuron] = threshold;
  }
}
