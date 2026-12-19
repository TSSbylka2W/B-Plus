const std = @import("std");
const bc = @import("../../src/compiler/gpu/dxil_bitcode.zig");
const dxil = @import("../../src/compiler/gpu/gpu_dxil.zig");

pub fn main() !void {
    var arena = std.heap.ArenaAllocator.init(std.heap.page_allocator);
    defer arena.deinit();
    const alloc = arena.allocator();

    _ = alloc;
    _ = dxil;
}
