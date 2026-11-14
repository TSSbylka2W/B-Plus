const std = @import("std");

pub fn main() !void {
    const n: i64 = 4000;
    var xs: [4000]i64 = undefined;

    var seed: i64 = 12345;
    var i: i64 = 0;
    while (i < n) : (i += 1) {
        seed = @mod(seed * 1103515245 + 12345, 2147483648);
        xs[@intCast(i)] = @mod(seed, 100000);
    }

    i = 1;
    while (i < n) : (i += 1) {
        const value = xs[@intCast(i)];
        var j = i - 1;
        while (j >= 0 and xs[@intCast(j)] > value) : (j -= 1) {
            xs[@intCast(j + 1)] = xs[@intCast(j)];
        }
        xs[@intCast(j + 1)] = value;
    }

    var checksum: i64 = 0;
    i = 0;
    while (i < n) : (i += 1) checksum = @mod(checksum * 31 + xs[@intCast(i)], 1000000007);

    var buf: [32]u8 = undefined;
    const s = try std.fmt.bufPrint(&buf, "{d}\n", .{checksum});
    try std.io.getStdOut().writeAll(s);
}
