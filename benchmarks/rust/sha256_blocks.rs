const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

fn sha256_compress(block: &[u8; 64], st: &mut [u32; 8]) {
    let mut w = [0_u32; 64];
    let mut i = 0;
    while i < 16 {
        let o = i * 4;
        w[i] = ((block[o] as u32) << 24)
            | ((block[o + 1] as u32) << 16)
            | ((block[o + 2] as u32) << 8)
            | (block[o + 3] as u32);
        i += 1;
    }
    while i < 64 {
        let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
        let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
        w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        i += 1;
    }
    let mut a = st[0];
    let mut b = st[1];
    let mut c = st[2];
    let mut d = st[3];
    let mut e = st[4];
    let mut f = st[5];
    let mut g = st[6];
    let mut h = st[7];
    i = 0;
    while i < 64 {
        let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
        let ch = (e & f) ^ ((!e) & g);
        let t1 = h.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
        let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
        let maj = (a & b) ^ (a & c) ^ (b & c);
        let t2 = s0.wrapping_add(maj);
        h = g;
        g = f;
        f = e;
        e = d.wrapping_add(t1);
        d = c;
        c = b;
        b = a;
        a = t1.wrapping_add(t2);
        i += 1;
    }
    st[0] = st[0].wrapping_add(a);
    st[1] = st[1].wrapping_add(b);
    st[2] = st[2].wrapping_add(c);
    st[3] = st[3].wrapping_add(d);
    st[4] = st[4].wrapping_add(e);
    st[5] = st[5].wrapping_add(f);
    st[6] = st[6].wrapping_add(g);
    st[7] = st[7].wrapping_add(h);
}

fn init_state(st: &mut [u32; 8]) {
    st[0] = 1779033703;
    st[1] = 3144134277;
    st[2] = 1013904242;
    st[3] = 2773480762;
    st[4] = 1359893119;
    st[5] = 2600822924;
    st[6] = 528734635;
    st[7] = 1541459225;
}

fn hash_blocks(st: &mut [u32; 8], count: i64) {
    let mut rng: i64 = 20240521;
    let mut block = [0_u8; 64];
    let mut b: i64 = 0;
    while b < count {
        let mut j = 0;
        while j < 64 {
            rng = (rng * 1103515245 + 12345) & 2147483647;
            block[j] = ((rng >> 16) & 255) as u8;
            j += 1;
        }
        sha256_compress(&block, st);
        b += 1;
    }
}

fn state_checksum(st: &[u32; 8]) -> i64 {
    let mut c: i64 = 2166136261;
    let mut i = 0;
    while i < 8 {
        c = (c * 131 + st[i] as i64 + 17) & 4294967295;
        i += 1;
    }
    c
}

fn main() {
    let mut st = [0_u32; 8];
    init_state(&mut st);
    hash_blocks(&mut st, 65536);
    let checksum = state_checksum(&st);
    println!("{}", checksum);
}
