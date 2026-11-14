const std = @import("std");

pub fn main() !void {
    var best: i64 = 0;
    var n: i64 = 1;
    while (n < 1_000_000) : (n += 1) {
        var x: i64 = n;
        var len: i64 = 1;
        while (x != 1) {
            if (@mod(x, 2) == 0) {
                x = @divTrunc(x, 2);
            } else {
                x = 3 * x + 1;
            }
            len += 1;
        }
        if (len > best) best = len;
    }
    var buf: [32]u8 = undefined;
    const s = try std.fmt.bufPrint(&buf, "{d}\n", .{best});
    try std.io.getStdOut().writeAll(s);
}
