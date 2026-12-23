// TypeScript equivalent of tui_render_bench.bplus (same cell grid, animation,
// dirty diff, ANSI byte accounting, circular output buffer and rolling hash).
// Run: bun tui_render_bench.ts

const W = 80, H = 24, N = 1920, FRAMES = 5000, CAP = 4096

function digits(v: number): number {
  if (v >= 1000) return 4
  if (v >= 100) return 3
  if (v >= 10) return 2
  return 1
}

const prev = new Int32Array(N).fill(-1)
const curr = new Int32Array(N)
const out = new Uint8Array(CAP)

let outLen = 0
let hash = 17
let changedTotal = 0

const started = performance.now()

for (let f = 0; f < FRAMES; f++) {
  // 1) Build the next frame.
  for (let y = 0; y < H; y++) {
    for (let x = 0; x < W; x++) {
      const idx = y * W + x
      const phase = (x + y * 3 + f) % 64
      const bg = 16 + Math.floor(phase / 4)
      let fg = 250 - Math.floor(phase / 3)
      if (phase < 8) fg = 231
      let ch = 32 + ((x * 7 + y * 13 + f) % 90)
      if (f % 12 === 0 && x === Math.floor(f / 12) % W) ch = 35
      curr[idx] = ch + fg * 256 + bg * 65536
    }
  }

  // 2) Dirty-cell diff + ANSI output encoding accounting.
  for (let y = 0; y < H; y++) {
    for (let x = 0; x < W; x++) {
      const idx = y * W + x
      const v = curr[idx]!
      if (v !== prev[idx]!) {
        const ch = v % 256
        const fg = Math.floor(v / 256) % 256
        const bg = Math.floor(v / 65536) % 256
        const bytes = 8 + digits(x + 1) + digits(y + 1) + 8 + digits(fg) + 8 + digits(bg)
        outLen += bytes
        const slot = outLen % CAP
        out[slot] = ch & 0xff
        hash = (hash * 131 + v + bytes) % 1000000007
        prev[idx] = v
        changedTotal++
      }
    }
  }
}

const elapsed = performance.now() - started

console.log("engine=typescript-bun")
console.log("frames=" + FRAMES)
console.log("elapsed_ms=" + elapsed.toFixed(3))
console.log("changed_cells=" + changedTotal)
console.log("out_bytes=" + outLen)
console.log("hash=" + hash)
console.log("out_sample=" + (out[0]! + out[17]! + out[1023]!))
