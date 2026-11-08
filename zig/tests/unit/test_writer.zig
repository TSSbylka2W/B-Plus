const std = @import("std");
const Writer = @import("../../src/compiler/gpu/dxil_bitcode.zig").Writer;

pub fn main() !void {
    var arena = std.heap.ArenaAllocator.init(std.heap.page_allocator);
    defer arena.deinit();
    const a = arena.allocator();

    var w = Writer.init(a);
    defer w.deinit();

    try w.enterBlock(8, 2);
    try w.enterBlock(14, 2);
    try w.enterBlock(7, 2);
    try w.exitBlock();
    try w.exitBlock();
    try w.exitBlock();

    const bc = try w.finish();

    const out = try std.fs.cwd().createFile("test_writer.bc", .{});
    defer out.close();
    try out.writeAll(bc);
    std.debug.print("Wrote {d} bytes\n", .{bc.len});
}
