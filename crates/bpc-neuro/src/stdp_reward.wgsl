struct StdpConfig {
  count: u32,
  reward_milli: i32,
  lr_milli: i32,
  decay_milli: i32,
  min_weight: i32,
  max_weight: i32,
  pad0: i32,
  pad1: i32,
};

@group(0) @binding(0) var<uniform> cfg: StdpConfig;
@group(0) @binding(1) var<storage, read_write> weights: array<i32>;
@group(0) @binding(2) var<storage, read_write> eligibility: array<i32>;

@compute @workgroup_size(64)
fn stdp_reward(@builtin(global_invocation_id) gid: vec3<u32>) {
  let idx = gid.x;
  if (idx >= cfg.count) {
    return;
  }
  let e = eligibility[idx];
  let modulated = (e * cfg.reward_milli) / 1000;
  let delta = (modulated * cfg.lr_milli) / 1000;
  weights[idx] = clamp(weights[idx] + delta, cfg.min_weight, cfg.max_weight);
  eligibility[idx] = (e * cfg.decay_milli) / 1000;
}
