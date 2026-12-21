fn isqrt(x: f64) -> f64 {
    let mut g: f64 = 0.5 * (x + 1.0);
    let mut i = 0;
    while i < 8 {
        g = 0.5 * (g + x / g);
        i += 1;
    }
    g
}

fn main() {
    let mut px = [1.0_f64, -2.0, 3.5, 0.5];
    let mut py = [0.5_f64, 2.0, -1.5, -3.0];
    let mut vx = [0.1_f64, -0.2, 0.05, 0.0];
    let mut vy = [0.0_f64, 0.1, 0.2, -0.15];
    let mass = [1.0_f64, 0.8, 1.2, 0.6];
    let mut steps: i64 = 0;
    let mut checksum: i64 = 0;
    while steps < 4000 {
        let mut i: usize = 0;
        while i < 4 {
            let mut fx: f64 = 0.0;
            let mut fy: f64 = 0.0;
            let mut j: usize = 0;
            while j < 4 {
                if i != j {
                    let dx = px[j] - px[i];
                    let dy = py[j] - py[i];
                    let r2 = dx * dx + dy * dy + 0.05;
                    let inv = 1.0 / (isqrt(r2) * r2 + 0.01);
                    let f = mass[j] * inv;
                    fx += dx * f;
                    fy += dy * f;
                }
                j += 1;
            }
            vx[i] += fx * 0.015625;
            vy[i] += fy * 0.015625;
            i += 1;
        }
        let mut k: usize = 0;
        while k < 4 {
            px[k] += vx[k] * 0.015625;
            py[k] += vy[k] * 0.015625;
            k += 1;
        }
        steps += 1;
        if steps % 50 == 0 {
            checksum += (px[0] * 256.0) as i64
                + (py[1] * 256.0) as i64
                + (px[2] * 256.0) as i64
                + (py[3] * 256.0) as i64;
        }
    }
    println!("{}", checksum);
}
