const std = @import("std");
const machine = @import("../../machine.zig");
const instruction = @import("../../core/instruction.zig");
const settings = @import("../../../../settings.zig");

pub const VerifyError = error{
    InvalidBlockTarget,
    EmptyBlock,
    BlockNotTerminated,
    UnreachableBlock,
    OutOfMemory,
};

pub fn verifyCFG(func: *const machine.MFunction) VerifyError!void {
    if (func.blocks.items.len == 0) return;

    var reachable = std.AutoHashMap(u32, void).init(func.allocator);
    defer reachable.deinit();

    try reachable.put(0, {});

    for (func.blocks.items, 0..) |*blk, i| {
        if (blk.instrs.items.len == 0) return error.EmptyBlock;

        const last = blk.instrs.items[blk.instrs.items.len - 1];
        const has_term = switch (last) {
            .jmp, .jcc, .ret, .trap => true,
            else => false,
        };
        if (!has_term) return error.BlockNotTerminated;

        // Collect successors from every branch in the block: MIR lowers
        // cond_br to `jcc` followed by `jmp`, so looking only at the last
        // instruction misses the jcc target.
        for (blk.instrs.items) |inst| {
            switch (inst) {
                .jmp => |j| {
                    if (j.target >= func.blocks.items.len) return error.InvalidBlockTarget;
                    try reachable.put(j.target, {});
                },
                .jcc => |j| {
                    if (j.target >= func.blocks.items.len) return error.InvalidBlockTarget;
                    try reachable.put(j.target, {});
                    if (i + 1 < func.blocks.items.len) {
                        try reachable.put(@intCast(i + 1), {});
                    }
                },
                else => {},
            }
        }
    }

    for (func.blocks.items, 0..) |_, i| {
        if (i == 0) continue;
        if (!reachable.contains(@intCast(i))) {
            if (settings.debug_ir) dumpUnreachable(func, i);
            return error.UnreachableBlock;
        }
    }
}

fn dumpUnreachable(func: *const machine.MFunction, unreachable_index: usize) void {
    std.debug.print("unreachable machine block {d} in '{s}'\n", .{ unreachable_index, func.name });
    for (func.blocks.items, 0..) |*blk, index| {
        std.debug.print("  b{d} '{s}' ({d} instrs)\n", .{ index, blk.name, blk.instrs.items.len });
        for (blk.instrs.items) |inst| {
            switch (inst) {
                .jmp => |value| std.debug.print("    jmp -> {d}\n", .{value.target}),
                .jcc => |value| std.debug.print("    jcc ({s}) -> {d}\n", .{ @tagName(value.cc), value.target }),
                .ret => std.debug.print("    ret\n", .{}),
                .trap => std.debug.print("    trap\n", .{}),
                else => {},
            }
        }
    }
}
