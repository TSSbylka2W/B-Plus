const std = @import("std");

pub fn main() !void {
    const n: i64 = 20_000_000;
    var sum: i64 = 0;
    var i: i64 = 1;
    while (i <= n) : (i += 1) sum += @rem(i * i, 97);
    var buf: [32]u8 = undefined;
    const s = try std.fmt.bufPrint(&buf, "{d}\n", .{sum});
    try std.io.getStdOut().writeAll(s);
}
