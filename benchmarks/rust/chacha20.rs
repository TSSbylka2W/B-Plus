fn rotl(x: i64, n: i64) -> i64 {
    ((x << n) | (x >> (32 - n))) & 0xffff_ffff
}

fn qr(s: &mut [i64; 16], a: usize, b: usize, c: usize, d: usize) {
    s[a] = (s[a] + s[b]) & 0xffff_ffff;
    s[d] = rotl(s[d] ^ s[a], 16);
    s[c] = (s[c] + s[d]) & 0xffff_ffff;
    s[b] = rotl(s[b] ^ s[c], 12);
    s[a] = (s[a] + s[b]) & 0xffff_ffff;
    s[d] = rotl(s[d] ^ s[a], 8);
    s[c] = (s[c] + s[d]) & 0xffff_ffff;
    s[b] = rotl(s[b] ^ s[c], 7);
}

fn main() {
    let mut s = [0_i64; 16];
    let mut acc: i64 = 0;
    let mut block: i64 = 0;
    while block < 400_000 {
        s[0] = 1_634_760_805;
        s[1] = 857_760_878;
        s[2] = 2_036_477_234;
        s[3] = 1_797_285_236;
        s[4] = 1_634_760_805;
        s[5] = 857_760_878;
        s[6] = 2_036_477_234;
        s[7] = 1_797_285_236;
        s[8] = 1_634_760_805;
        s[9] = 857_760_878;
        s[10] = 2_036_477_234;
        s[11] = 1_797_285_236;
        s[12] = block & 0xffff_ffff;
        s[13] = 0;
        s[14] = 7;
        s[15] = 12_345;
        let mut round = 0;
        while round < 10 {
            qr(&mut s, 0, 4, 8, 12);
            qr(&mut s, 1, 5, 9, 13);
            qr(&mut s, 2, 6, 10, 14);
            qr(&mut s, 3, 7, 11, 15);
            qr(&mut s, 0, 5, 10, 15);
            qr(&mut s, 1, 6, 11, 12);
            qr(&mut s, 2, 7, 8, 13);
            qr(&mut s, 3, 4, 9, 14);
            round += 1;
        }
        acc = (acc + s[0] + s[5] + s[10] + s[15]) & 0xffff_ffff;
        block += 1;
    }
    println!("{}", acc);
}
