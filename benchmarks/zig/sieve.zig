const std = @import("std");

pub fn main() !void {
    const n: i64 = 50_000;
    var flags: [50001]i64 = [_]i64{0} ** 50001;
    var i: i64 = 2;
    while (i * i <= n) : (i += 1) {
        if (flags[@intCast(i)] == 0) {
            var j: i64 = i * i;
            while (j <= n) : (j += i) flags[@intCast(j)] = 1;
        }
    }
    var count: i64 = 0;
    var k: i64 = 2;
    while (k <= n) : (k += 1) {
        if (flags[@intCast(k)] == 0) count += 1;
    }
    var buf: [32]u8 = undefined;
    const s = try std.fmt.bufPrint(&buf, "{d}\n", .{count});
    try std.io.getStdOut().writeAll(s);
}
