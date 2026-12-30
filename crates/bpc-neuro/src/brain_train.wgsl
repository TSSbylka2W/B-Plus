struct Config {
  neurons: u32,
  op_count: u32,
  pad0: u32,
  pad1: u32,
};

@group(0) @binding(0) var<uniform> cfg: Config;
@group(0) @binding(1) var<storage, read_write> layer0: array<atomic<i32>>;
@group(0) @binding(2) var<storage, read_write> layer1: array<atomic<i32>>;
@group(0) @binding(3) var<storage, read_write> layer2: array<atomic<i32>>;
@group(0) @binding(4) var<storage, read_write> layer3: array<atomic<i32>>;
@group(0) @binding(5) var<storage, read> ops: array<u32>;
@group(0) @binding(6) var<storage, read_write> stats: array<atomic<u32>>;

@compute @workgroup_size(64)
fn brain_train(@builtin(global_invocation_id) gid: vec3<u32>) {
  let op = gid.x;
  if (op >= cfg.op_count) {
    return;
  }
  let word = ops[op * 2u];
  let index = word & 0x00ffffffu;
  let layer = word >> 24u;
  let delta = bitcast<i32>(ops[op * 2u + 1u]);
  let cells = cfg.neurons * cfg.neurons;
  if (index >= cells || delta == 0) {
    return;
  }
  if (layer == 0u) {
    atomicAdd(&layer0[index], delta);
  } else if (layer == 1u) {
    atomicAdd(&layer1[index], delta);
  } else if (layer == 2u) {
    atomicAdd(&layer2[index], delta);
  } else if (layer == 3u) {
    atomicAdd(&layer3[index], delta);
  } else {
    return;
  }
  atomicAdd(&stats[0], 1u);
  atomicAdd(&stats[1], 1u);
}
