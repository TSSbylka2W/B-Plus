const std = @import("std");

pub fn main() !void {
    const n: i64 = 64;
    var a: [4096]i64 = undefined;
    var b: [4096]i64 = undefined;
    var c: [4096]i64 = [_]i64{0} ** 4096;

    var i: i64 = 0;
    while (i < n * n) : (i += 1) {
        a[@intCast(i)] = @mod(i, 7);
        b[@intCast(i)] = @mod(i, 5);
    }

    i = 0;
    while (i < n) : (i += 1) {
        var k: i64 = 0;
        while (k < n) : (k += 1) {
            var j: i64 = 0;
            while (j < n) : (j += 1) {
                c[@intCast(i * n + j)] += a[@intCast(i * n + k)] * b[@intCast(k * n + j)];
            }
        }
    }

    var checksum: i64 = 0;
    i = 0;
    while (i < n * n) : (i += 1) checksum += c[@intCast(i)];

    var buf: [32]u8 = undefined;
    const s = try std.fmt.bufPrint(&buf, "{d}\n", .{checksum});
    try std.io.getStdOut().writeAll(s);
}
