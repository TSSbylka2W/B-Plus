const std = @import("std");
const backend = @import("../../src/compiler/backend/backend.zig");
const bir = backend.bir;
const bir_cpu = backend.bir_cpu;
const bir_mem2reg = backend.bir_mem2reg;
const mir = backend.mir;
const mir_x64 = backend.mir_x64;
const bir_sccp = backend.bir_sccp;

pub fn main() !void {
    var arena = std.heap.ArenaAllocator.init(std.heap.page_allocator);
    defer arena.deinit();
    const alloc = arena.allocator();
    const stdout = std.io.getStdOut().writer();

    try testSimpleRetConst(alloc, stdout);
    try testSimpleAdd(alloc, stdout);
    try testIfElse(alloc, stdout);
    try testIfElseWithPhi(alloc, stdout);
    try testNeg(alloc, stdout);
    try testNestedIfWithPhi(alloc, stdout);
    try testLoopWithPhi(alloc, stdout);
    try testCriticalEdgePhi(alloc, stdout);
    try testOptComparison(alloc, stdout);
    try testFloatArithmetic(alloc, stdout);
    try testFloatMulDiv(alloc, stdout);

    try stdout.print("\n=== ALL BIR→MIR E2E TESTS PASSED ===\n", .{});
}

fn executeCode(code: []const u8) i64 {
    const w = std.os.windows;
    const mem = w.VirtualAlloc(null, code.len, w.MEM_COMMIT | w.MEM_RESERVE, w.PAGE_EXECUTE_READWRITE) catch {
        @panic("VirtualAlloc failed");
    };
    defer _ = w.VirtualFree(mem, 0, w.MEM_RELEASE);
    @memcpy(@as([*]u8, @ptrCast(mem))[0..code.len], code);
    const func: *const fn () callconv(.C) i64 = @ptrCast(@alignCast(mem));
    return func();
}

fn dumpMIRInsts(writer: anytype, mfunc: *const mir.MFunction) !void {
    for (mfunc.blocks.items, 0..) |block, bi| {
        try writer.print("  b{d} '{s}':\n", .{ bi, block.label });
        for (block.instrs.items, 0..) |inst, ii| {
            try writer.print("    {d}: ", .{ii});
            switch (inst) {
                .mov => |m| {
                    try writer.print("mov v{d}, ", .{m.dst.vreg});
                    dumpMIROp(writer, m.src) catch {};
                },
                .add => |m| {
                    try writer.print("add v{d}, ", .{m.dst.vreg});
                    dumpMIROp(writer, m.src) catch {};
                },
                .sub => |m| {
                    try writer.print("sub v{d}, ", .{m.dst.vreg});
                    dumpMIROp(writer, m.src) catch {};
                },
                .imul => |m| {
                    try writer.print("imul v{d}, ", .{m.dst.vreg});
                    dumpMIROp(writer, m.src) catch {};
                },
                .idiv => |m| {
                    try writer.print("idiv v{d}, v{d} -> q:v{d} r:v{d}", .{ m.dividend.vreg, m.divisor.vreg, m.quotient.vreg, m.remainder.vreg });
                },
                .cmp => |m| {
                    try writer.print("cmp {s} ", .{@tagName(m.cc)});
                    dumpMIROp(writer, m.a) catch {};
                    try writer.print(", ", .{});
                    dumpMIROp(writer, m.b) catch {};
                },
                .cmp_flags => |m| {
                    try writer.print("cmp_flags ", .{});
                    dumpMIROp(writer, m.a) catch {};
                    try writer.print(", ", .{});
                    dumpMIROp(writer, m.b) catch {};
                },
                .jmp => |m| try writer.print("jmp b{d}", .{m.target}),
                .jcc => |m| try writer.print("jcc {s} b{d}", .{ @tagName(m.cc), m.target }),
                .alloca => |m| try writer.print("alloca v{d}", .{m.dst.vreg}),
                .load => |m| {
                    try writer.print("load v{d}, ", .{m.dst.vreg});
                    dumpMIROp(writer, m.ptr) catch {};
                },
                .store => |m| {
                    try writer.print("store ", .{});
                    dumpMIROp(writer, m.ptr) catch {};
                    try writer.print(", ", .{});
                    dumpMIROp(writer, m.src) catch {};
                },
                .call => |m| try writer.print("call v{d}", .{m.dst.vreg}),
                .ret => |m| switch (m) {
                    .void_ret => try writer.print("ret void", .{}),
                    .value => |v| {
                        try writer.print("ret ", .{});
                        dumpMIROp(writer, v) catch {};
                    },
                },
                .phi => |p| {
                    try writer.print("phi v{d}", .{p.dst.vreg});
                },
                else => {
                    try writer.print("{s}", .{@tagName(inst)});
                },
            }
            try writer.writeAll("\n");
        }
    }
}

fn dumpMIROp(writer: anytype, op: mir.MOperand) !void {
    switch (op) {
        .vreg => |v| try writer.print("v{d}", .{v}),
        .imm => |v| try writer.print("#{}", .{v}),
        .phys => |v| try writer.print("phys({d})", .{v}),
        .mem => |m| try writer.print("mem(base={d}+{d})", .{ m.base, m.offset }),
    }
}

const PipelineResult = struct {
    code: []const u8,
    mfuncs: []mir.MFunction,

    fn deinit(self: *PipelineResult, alloc: std.mem.Allocator) void {
        for (self.mfuncs) |*mf| mf.deinit();
        alloc.free(self.mfuncs);
    }
};

fn runPipeline(alloc: std.mem.Allocator, mod: *bir.Module) !PipelineResult {
    const mfuncs = try bir_cpu.lowerModuleToMir(alloc, mod);
    errdefer {
        for (mfuncs) |*mf| mf.deinit();
        alloc.free(mfuncs);
    }

    const emit = try mir_x64.emitModule(mfuncs);
    return .{
        .code = try alloc.dupe(u8, emit.code.items),
        .mfuncs = mfuncs,
    };
}

fn testSimpleRetConst(alloc: std.mem.Allocator, stdout: anytype) !void {
    try stdout.writeAll("--- testSimpleRetConst ---\n");

    var mod = bir.Module.init(alloc);
    defer mod.deinit();

    const i64_ty = try mod.types.scalarType(.i64);
    const func_id = try mod.addFunction("main", i64_ty, .entry);
    const b0 = try mod.addBlock(func_id, "entry");

    const c42 = try mod.addInst(func_id, b0, .{
        .op = .@"const",
        .ty = i64_ty,
        .result = bir.NO_VALUE,
        .operands = &.{},
        .data = .{ .const_data = .{ .int = 42 } },
    });
    _ = try mod.addInst(func_id, b0, .{
        .op = .ret,
        .ty = i64_ty,
        .result = bir.NO_VALUE,
        .operands = try alloc.dupe(bir.ValueId, &.{c42}),
        .data = .{ .none = {} },
    });

    var result = try runPipeline(alloc, &mod);
    defer result.deinit(alloc);

    try stdout.print("  BIR: 1 block, MIR: {d} blocks, code: {d} bytes\n", .{
        result.mfuncs[0].blocks.items.len,
        result.code.len,
    });
    try dumpMIRInsts(stdout, &result.mfuncs[0]);

    try std.testing.expect(result.code.len > 0);

    const actual = executeCode(result.code);
    try stdout.print("  execute() returned: {d} (expected 42)\n", .{actual});
    try std.testing.expectEqual(@as(i64, 42), actual);
    try stdout.print("  PASS\n\n", .{});
}

fn testSimpleAdd(alloc: std.mem.Allocator, stdout: anytype) !void {
    try stdout.writeAll("--- testSimpleAdd ---\n");

    var mod = bir.Module.init(alloc);
    defer mod.deinit();

    const i64_ty = try mod.types.scalarType(.i64);
    const func_id = try mod.addFunction("main", i64_ty, .entry);
    const b0 = try mod.addBlock(func_id, "entry");

    const c10 = try mod.addInst(func_id, b0, .{
        .op = .@"const",
        .ty = i64_ty,
        .result = bir.NO_VALUE,
        .operands = &.{},
        .data = .{ .const_data = .{ .int = 10 } },
    });
    const c20 = try mod.addInst(func_id, b0, .{
        .op = .@"const",
        .ty = i64_ty,
        .result = bir.NO_VALUE,
        .operands = &.{},
        .data = .{ .const_data = .{ .int = 20 } },
    });
    const sum = try mod.addInst(func_id, b0, .{
        .op = .add,
        .ty = i64_ty,
        .result = bir.NO_VALUE,
        .operands = try alloc.dupe(bir.ValueId, &.{ c10, c20 }),
        .data = .{ .none = {} },
    });
    _ = try mod.addInst(func_id, b0, .{
        .op = .ret,
        .ty = i64_ty,
        .result = bir.NO_VALUE,
        .operands = try alloc.dupe(bir.ValueId, &.{sum}),
        .data = .{ .none = {} },
    });

    var result = try runPipeline(alloc, &mod);
    defer result.deinit(alloc);

    try stdout.print("  BIR: 1 block, MIR: {d} blocks, code: {d} bytes\n", .{
        result.mfuncs[0].blocks.items.len,
        result.code.len,
    });
    try dumpMIRInsts(stdout, &result.mfuncs[0]);

    try std.testing.expect(result.code.len > 0);

    const actual = executeCode(result.code);
    try stdout.print("  execute() returned: {d} (expected 30)\n", .{actual});
    try std.testing.expectEqual(@as(i64, 30), actual);
    try stdout.print("  PASS\n\n", .{});
}

fn testIfElse(alloc: std.mem.Allocator, stdout: anytype) !void {
    try stdout.writeAll("--- testIfElse ---\n");

    var mod = bir.Module.init(alloc);
    defer mod.deinit();

    const i64_ty = try mod.types.scalarType(.i64);
    const i1_ty = try mod.types.scalarType(.i1);
    const func_id = try mod.addFunction("main", i64_ty, .entry);

    const b_entry = try mod.addBlock(func_id, "entry");
    const b_then = try mod.addBlock(func_id, "if.then");
    const b_else = try mod.addBlock(func_id, "if.else");
    const b_merge = try mod.addBlock(func_id, "if.merge");

    const cond = try mod.addInst(func_id, b_entry, .{
        .op = .@"const",
        .ty = i1_ty,
        .result = bir.NO_VALUE,
        .operands = &.{},
        .data = .{ .const_data = .{ .bool = true } },
    });
    _ = try mod.addInst(func_id, b_entry, .{
        .op = .cond_br,
        .ty = try mod.types.voidType(),
        .result = bir.NO_VALUE,
        .operands = try alloc.dupe(bir.ValueId, &.{cond}),
        .data = .{ .cond_branch = .{ .cond = cond, .then_block = b_then, .else_block = b_else } },
    });

    const c10 = try mod.addInst(func_id, b_then, .{
        .op = .@"const",
        .ty = i64_ty,
        .result = bir.NO_VALUE,
        .operands = &.{},
        .data = .{ .const_data = .{ .int = 10 } },
    });
    _ = try mod.addInst(func_id, b_then, .{
        .op = .br,
        .ty = try mod.types.voidType(),
        .result = bir.NO_VALUE,
        .operands = &.{},
        .data = .{ .block_target = b_merge },
    });

    const c20 = try mod.addInst(func_id, b_else, .{
        .op = .@"const",
        .ty = i64_ty,
        .result = bir.NO_VALUE,
        .operands = &.{},
        .data = .{ .const_data = .{ .int = 20 } },
    });
    _ = try mod.addInst(func_id, b_else, .{
        .op = .br,
        .ty = try mod.types.voidType(),
        .result = bir.NO_VALUE,
        .operands = &.{},
        .data = .{ .block_target = b_merge },
    });

    const c0 = try mod.addInst(func_id, b_merge, .{
        .op = .@"const",
        .ty = i64_ty,
        .result = bir.NO_VALUE,
        .operands = &.{},
        .data = .{ .const_data = .{ .int = 0 } },
    });
    _ = try mod.addInst(func_id, b_merge, .{
        .op = .ret,
        .ty = i64_ty,
        .result = bir.NO_VALUE,
        .operands = try alloc.dupe(bir.ValueId, &.{c0}),
        .data = .{ .none = {} },
    });

    _ = c10;
    _ = c20;

    var result = try runPipeline(alloc, &mod);
    defer result.deinit(alloc);

    try stdout.print("  MIR: {d} blocks, code: {d} bytes\n", .{
        result.mfuncs[0].blocks.items.len,
        result.code.len,
    });
    try dumpMIRInsts(stdout, &result.mfuncs[0]);

    try std.testing.expect(result.code.len > 0);

    const actual = executeCode(result.code);
    try stdout.print("  execute() returned: {d} (expected 0)\n", .{actual});
    try std.testing.expectEqual(@as(i64, 0), actual);
    try stdout.print("  PASS\n\n", .{});
}

fn testIfElseWithPhi(alloc: std.mem.Allocator, stdout: anytype) !void {
    try stdout.writeAll("--- testIfElseWithPhi ---\n");

    var mod = bir.Module.init(alloc);
    defer mod.deinit();

    const i64_ty = try mod.types.scalarType(.i64);
    const i1_ty = try mod.types.scalarType(.i1);
    const func_id = try mod.addFunction("main", i64_ty, .entry);

    const b_entry = try mod.addBlock(func_id, "entry");
    const b_then = try mod.addBlock(func_id, "if.then");
    const b_else = try mod.addBlock(func_id, "if.else");
    const b_merge = try mod.addBlock(func_id, "if.merge");

    const alloca_val = try mod.addInst(func_id, b_entry, .{
        .op = .alloca,
        .ty = i64_ty,
        .result = bir.NO_VALUE,
        .operands = &.{},
        .data = .{ .none = {} },
    });
    const c10 = try mod.addInst(func_id, b_entry, .{
        .op = .@"const",
        .ty = i64_ty,
        .result = bir.NO_VALUE,
        .operands = &.{},
        .data = .{ .const_data = .{ .int = 10 } },
    });
    const c20 = try mod.addInst(func_id, b_entry, .{
        .op = .@"const",
        .ty = i64_ty,
        .result = bir.NO_VALUE,
        .operands = &.{},
        .data = .{ .const_data = .{ .int = 20 } },
    });
    const cond = try mod.addInst(func_id, b_entry, .{
        .op = .@"const",
        .ty = i1_ty,
        .result = bir.NO_VALUE,
        .operands = &.{},
        .data = .{ .const_data = .{ .bool = true } },
    });
    _ = try mod.addInst(func_id, b_entry, .{
        .op = .store,
        .ty = i64_ty,
        .result = bir.NO_VALUE,
        .operands = try alloc.dupe(bir.ValueId, &.{ alloca_val, c10 }),
        .data = .{ .none = {} },
    });
    _ = try mod.addInst(func_id, b_entry, .{
        .op = .store,
        .ty = i64_ty,
        .result = bir.NO_VALUE,
        .operands = try alloc.dupe(bir.ValueId, &.{ alloca_val, c20 }),
        .data = .{ .none = {} },
    });
    _ = try mod.addInst(func_id, b_entry, .{
        .op = .cond_br,
        .ty = try mod.types.voidType(),
        .result = bir.NO_VALUE,
        .operands = try alloc.dupe(bir.ValueId, &.{cond}),
        .data = .{ .cond_branch = .{ .cond = cond, .then_block = b_then, .else_block = b_else } },
    });

    _ = try mod.addInst(func_id, b_then, .{
        .op = .store,
        .ty = i64_ty,
        .result = bir.NO_VALUE,
        .operands = try alloc.dupe(bir.ValueId, &.{ alloca_val, c10 }),
        .data = .{ .none = {} },
    });
    _ = try mod.addInst(func_id, b_then, .{
        .op = .br,
        .ty = try mod.types.voidType(),
        .result = bir.NO_VALUE,
        .operands = &.{},
        .data = .{ .block_target = b_merge },
    });

    _ = try mod.addInst(func_id, b_else, .{
        .op = .store,
        .ty = i64_ty,
        .result = bir.NO_VALUE,
        .operands = try alloc.dupe(bir.ValueId, &.{ alloca_val, c20 }),
        .data = .{ .none = {} },
    });
    _ = try mod.addInst(func_id, b_else, .{
        .op = .br,
        .ty = try mod.types.voidType(),
        .result = bir.NO_VALUE,
        .operands = &.{},
        .data = .{ .block_target = b_merge },
    });

    const loaded = try mod.addInst(func_id, b_merge, .{
        .op = .load,
        .ty = i64_ty,
        .result = bir.NO_VALUE,
        .operands = try alloc.dupe(bir.ValueId, &.{alloca_val}),
        .data = .{ .none = {} },
    });
    _ = try mod.addInst(func_id, b_merge, .{
        .op = .ret,
        .ty = i64_ty,
        .result = bir.NO_VALUE,
        .operands = try alloc.dupe(bir.ValueId, &.{loaded}),
        .data = .{ .none = {} },
    });

    var pm = bir.PassManager.init(alloc);
    defer pm.deinit();
    try pm.addPass(bir_mem2reg.Mem2RegPass);
    var am = bir.AnalysisManager.init(alloc, &mod);
    defer am.deinit();
    var ctx = bir.PassContext{
        .module = &mod,
        .analysis = &am,
        .allocator = alloc,
    };
    try pm.run(&ctx);

    try stdout.writeAll("  after mem2reg:\n");
    {
        const func_b = mod.getFunction(func_id);
        for (func_b.blocks.items, 0..) |blk, bi| {
            try stdout.print("    b{d} '{s}':\n", .{ bi, blk.label });
            for (blk.instrs.items) |inst| {
                if (inst.op == .phi) {
                    try stdout.print("      phi [", .{});
                    for (inst.data.phi_incoming, 0..) |inc, ii| {
                        if (ii > 0) try stdout.writeAll(", ");
                        try stdout.print("(v{d}, b{d})", .{ inc.value, inc.block });
                    }
                    try stdout.writeAll("]\n");
                } else {
                    try stdout.print("      {s} ops=[", .{@tagName(inst.op)});
                    for (inst.operands, 0..) |op, oi| {
                        if (oi > 0) try stdout.writeAll(", ");
                        try stdout.print("{d}", .{op});
                    }
                    try stdout.writeAll("]\n");
                }
            }
        }
    }

    var result = try runPipeline(alloc, &mod);
    defer result.deinit(alloc);

    try stdout.print("  MIR: {d} blocks, code: {d} bytes\n", .{
        result.mfuncs[0].blocks.items.len,
        result.code.len,
    });
    try dumpMIRInsts(stdout, &result.mfuncs[0]);

    try std.testing.expect(result.code.len > 0);

    const actual = executeCode(result.code);
    try stdout.print("  execute() returned: {d} (expected 10)\n", .{actual});
    try std.testing.expectEqual(@as(i64, 10), actual);
    try stdout.print("  PASS\n\n", .{});
}

fn testNeg(alloc: std.mem.Allocator, stdout: anytype) !void {
    try stdout.writeAll("--- testNeg ---\n");

    var mod = bir.Module.init(alloc);
    defer mod.deinit();

    const i64_ty = try mod.types.scalarType(.i64);
    const func_id = try mod.addFunction("main", i64_ty, .entry);
    const b0 = try mod.addBlock(func_id, "entry");

    const c5 = try mod.addInst(func_id, b0, .{
        .op = .@"const",
        .ty = i64_ty,
        .result = bir.NO_VALUE,
        .operands = &.{},
        .data = .{ .const_data = .{ .int = 5 } },
    });
    const neg_val = try mod.addInst(func_id, b0, .{
        .op = .neg,
        .ty = i64_ty,
        .result = bir.NO_VALUE,
        .operands = try alloc.dupe(bir.ValueId, &.{c5}),
        .data = .{ .none = {} },
    });
    _ = try mod.addInst(func_id, b0, .{
        .op = .ret,
        .ty = i64_ty,
        .result = bir.NO_VALUE,
        .operands = try alloc.dupe(bir.ValueId, &.{neg_val}),
        .data = .{ .none = {} },
    });

    var result = try runPipeline(alloc, &mod);
    defer result.deinit(alloc);

    try stdout.print("  MIR: {d} blocks, code: {d} bytes\n", .{
        result.mfuncs[0].blocks.items.len,
        result.code.len,
    });
    try dumpMIRInsts(stdout, &result.mfuncs[0]);

    try std.testing.expect(result.code.len > 0);

    const actual = executeCode(result.code);
    try stdout.print("  execute() returned: {d} (expected -5)\n", .{actual});
    try std.testing.expectEqual(@as(i64, -5), actual);
    try stdout.print("  PASS\n\n", .{});
}

fn testNestedIfWithPhi(alloc: std.mem.Allocator, stdout: anytype) !void {
    try stdout.writeAll("--- testNestedIfWithPhi ---\n");

    var mod = bir.Module.init(alloc);
    defer mod.deinit();

    const i64_ty = try mod.types.scalarType(.i64);
    const i1_ty = try mod.types.scalarType(.i1);
    const func_id = try mod.addFunction("main", i64_ty, .entry);

    const b_entry = try mod.addBlock(func_id, "entry");
    const b_outer_then = try mod.addBlock(func_id, "outer.then");
    const b_outer_else = try mod.addBlock(func_id, "outer.else");
    const b_inner_then = try mod.addBlock(func_id, "inner.then");
    const b_inner_else = try mod.addBlock(func_id, "inner.else");
    const b_inner_merge = try mod.addBlock(func_id, "inner.merge");
    const b_outer_merge = try mod.addBlock(func_id, "outer.merge");

    const alloca_val = try mod.addInst(func_id, b_entry, .{
        .op = .alloca,
        .ty = i64_ty,
        .result = bir.NO_VALUE,
        .operands = &.{},
        .data = .{ .none = {} },
    });
    const c10 = try mod.addInst(func_id, b_entry, .{
        .op = .@"const",
        .ty = i64_ty,
        .result = bir.NO_VALUE,
        .operands = &.{},
        .data = .{ .const_data = .{ .int = 10 } },
    });
    const c20 = try mod.addInst(func_id, b_entry, .{
        .op = .@"const",
        .ty = i64_ty,
        .result = bir.NO_VALUE,
        .operands = &.{},
        .data = .{ .const_data = .{ .int = 20 } },
    });
    _ = try mod.addInst(func_id, b_entry, .{
        .op = .store,
        .ty = i64_ty,
        .result = bir.NO_VALUE,
        .operands = try alloc.dupe(bir.ValueId, &.{ alloca_val, c10 }),
        .data = .{ .none = {} },
    });
    _ = try mod.addInst(func_id, b_entry, .{
        .op = .store,
        .ty = i64_ty,
        .result = bir.NO_VALUE,
        .operands = try alloc.dupe(bir.ValueId, &.{ alloca_val, c20 }),
        .data = .{ .none = {} },
    });
    const true_val = try mod.addInst(func_id, b_entry, .{
        .op = .@"const",
        .ty = i1_ty,
        .result = bir.NO_VALUE,
        .operands = &.{},
        .data = .{ .const_data = .{ .bool = true } },
    });
    _ = try mod.addInst(func_id, b_entry, .{
        .op = .cond_br,
        .ty = try mod.types.voidType(),
        .result = bir.NO_VALUE,
        .operands = try alloc.dupe(bir.ValueId, &.{true_val}),
        .data = .{ .cond_branch = .{ .cond = true_val, .then_block = b_outer_then, .else_block = b_outer_else } },
    });

    const false_val = try mod.addInst(func_id, b_outer_then, .{
        .op = .@"const",
        .ty = i1_ty,
        .result = bir.NO_VALUE,
        .operands = &.{},
        .data = .{ .const_data = .{ .bool = false } },
    });
    _ = try mod.addInst(func_id, b_outer_then, .{
        .op = .cond_br,
        .ty = try mod.types.voidType(),
        .result = bir.NO_VALUE,
        .operands = try alloc.dupe(bir.ValueId, &.{false_val}),
        .data = .{ .cond_branch = .{ .cond = false_val, .then_block = b_inner_then, .else_block = b_inner_else } },
    });

    const c100 = try mod.addInst(func_id, b_inner_then, .{
        .op = .@"const",
        .ty = i64_ty,
        .result = bir.NO_VALUE,
        .operands = &.{},
        .data = .{ .const_data = .{ .int = 100 } },
    });
    _ = try mod.addInst(func_id, b_inner_then, .{
        .op = .store,
        .ty = i64_ty,
        .result = bir.NO_VALUE,
        .operands = try alloc.dupe(bir.ValueId, &.{ alloca_val, c100 }),
        .data = .{ .none = {} },
    });
    _ = try mod.addInst(func_id, b_inner_then, .{
        .op = .br,
        .ty = try mod.types.voidType(),
        .result = bir.NO_VALUE,
        .operands = &.{},
        .data = .{ .block_target = b_inner_merge },
    });

    const c200 = try mod.addInst(func_id, b_inner_else, .{
        .op = .@"const",
        .ty = i64_ty,
        .result = bir.NO_VALUE,
        .operands = &.{},
        .data = .{ .const_data = .{ .int = 200 } },
    });
    _ = try mod.addInst(func_id, b_inner_else, .{
        .op = .store,
        .ty = i64_ty,
        .result = bir.NO_VALUE,
        .operands = try alloc.dupe(bir.ValueId, &.{ alloca_val, c200 }),
        .data = .{ .none = {} },
    });
    _ = try mod.addInst(func_id, b_inner_else, .{
        .op = .br,
        .ty = try mod.types.voidType(),
        .result = bir.NO_VALUE,
        .operands = &.{},
        .data = .{ .block_target = b_inner_merge },
    });

    _ = try mod.addInst(func_id, b_inner_merge, .{
        .op = .load,
        .ty = i64_ty,
        .result = bir.NO_VALUE,
        .operands = try alloc.dupe(bir.ValueId, &.{alloca_val}),
        .data = .{ .none = {} },
    });
    _ = try mod.addInst(func_id, b_inner_merge, .{
        .op = .br,
        .ty = try mod.types.voidType(),
        .result = bir.NO_VALUE,
        .operands = &.{},
        .data = .{ .block_target = b_outer_merge },
    });

    const c300 = try mod.addInst(func_id, b_outer_else, .{
        .op = .@"const",
        .ty = i64_ty,
        .result = bir.NO_VALUE,
        .operands = &.{},
        .data = .{ .const_data = .{ .int = 300 } },
    });
    _ = try mod.addInst(func_id, b_outer_else, .{
        .op = .store,
        .ty = i64_ty,
        .result = bir.NO_VALUE,
        .operands = try alloc.dupe(bir.ValueId, &.{ alloca_val, c300 }),
        .data = .{ .none = {} },
    });
    _ = try mod.addInst(func_id, b_outer_else, .{
        .op = .br,
        .ty = try mod.types.voidType(),
        .result = bir.NO_VALUE,
        .operands = &.{},
        .data = .{ .block_target = b_outer_merge },
    });

    const loaded = try mod.addInst(func_id, b_outer_merge, .{
        .op = .load,
        .ty = i64_ty,
        .result = bir.NO_VALUE,
        .operands = try alloc.dupe(bir.ValueId, &.{alloca_val}),
        .data = .{ .none = {} },
    });
    _ = try mod.addInst(func_id, b_outer_merge, .{
        .op = .ret,
        .ty = i64_ty,
        .result = bir.NO_VALUE,
        .operands = try alloc.dupe(bir.ValueId, &.{loaded}),
        .data = .{ .none = {} },
    });

    var pm = bir.PassManager.init(alloc);
    defer pm.deinit();
    try pm.addPass(bir_mem2reg.Mem2RegPass);
    var am = bir.AnalysisManager.init(alloc, &mod);
    defer am.deinit();
    var ctx = bir.PassContext{ .module = &mod, .analysis = &am, .allocator = alloc };
    try pm.run(&ctx);

    var result = try runPipeline(alloc, &mod);
    defer result.deinit(alloc);

    try stdout.print("  MIR: {d} blocks, code: {d} bytes\n", .{
        result.mfuncs[0].blocks.items.len,
        result.code.len,
    });
    try dumpMIRInsts(stdout, &result.mfuncs[0]);

    try std.testing.expect(result.code.len > 0);

    const actual = executeCode(result.code);
    try stdout.print("  execute() returned: {d} (expected 200)\n", .{actual});
    try std.testing.expectEqual(@as(i64, 200), actual);
    try stdout.print("  PASS\n\n", .{});
}

fn testLoopWithPhi(alloc: std.mem.Allocator, stdout: anytype) !void {
    try stdout.writeAll("--- testLoopWithPhi ---\n");

    var mod = bir.Module.init(alloc);
    defer mod.deinit();

    const i64_ty = try mod.types.scalarType(.i64);
    const i1_ty = try mod.types.scalarType(.i1);
    const func_id = try mod.addFunction("main", i64_ty, .entry);

    const b_entry = try mod.addBlock(func_id, "entry");
    const b_header = try mod.addBlock(func_id, "header");
    const b_body = try mod.addBlock(func_id, "body");
    const b_exit = try mod.addBlock(func_id, "exit");

    const alloca_val = try mod.addInst(func_id, b_entry, .{
        .op = .alloca,
        .ty = i64_ty,
        .result = bir.NO_VALUE,
        .operands = &.{},
        .data = .{ .none = {} },
    });
    const c0 = try mod.addInst(func_id, b_entry, .{
        .op = .@"const",
        .ty = i64_ty,
        .result = bir.NO_VALUE,
        .operands = &.{},
        .data = .{ .const_data = .{ .int = 0 } },
    });
    _ = try mod.addInst(func_id, b_entry, .{
        .op = .store,
        .ty = i64_ty,
        .result = bir.NO_VALUE,
        .operands = try alloc.dupe(bir.ValueId, &.{ alloca_val, c0 }),
        .data = .{ .none = {} },
    });
    _ = try mod.addInst(func_id, b_entry, .{
        .op = .br,
        .ty = try mod.types.voidType(),
        .result = bir.NO_VALUE,
        .operands = &.{},
        .data = .{ .block_target = b_header },
    });

    const c10 = try mod.addInst(func_id, b_header, .{
        .op = .@"const",
        .ty = i64_ty,
        .result = bir.NO_VALUE,
        .operands = &.{},
        .data = .{ .const_data = .{ .int = 10 } },
    });
    const cur_header = try mod.addInst(func_id, b_header, .{
        .op = .load,
        .ty = i64_ty,
        .result = bir.NO_VALUE,
        .operands = try alloc.dupe(bir.ValueId, &.{alloca_val}),
        .data = .{ .none = {} },
    });
    const cmp_lt = try mod.addInst(func_id, b_header, .{
        .op = .lt,
        .ty = i1_ty,
        .result = bir.NO_VALUE,
        .operands = try alloc.dupe(bir.ValueId, &.{ cur_header, c10 }),
        .data = .{ .none = {} },
    });
    _ = try mod.addInst(func_id, b_header, .{
        .op = .cond_br,
        .ty = try mod.types.voidType(),
        .result = bir.NO_VALUE,
        .operands = try alloc.dupe(bir.ValueId, &.{cmp_lt}),
        .data = .{ .cond_branch = .{ .cond = cmp_lt, .then_block = b_body, .else_block = b_exit } },
    });

    const cur_body = try mod.addInst(func_id, b_body, .{
        .op = .load,
        .ty = i64_ty,
        .result = bir.NO_VALUE,
        .operands = try alloc.dupe(bir.ValueId, &.{alloca_val}),
        .data = .{ .none = {} },
    });
    const c1 = try mod.addInst(func_id, b_body, .{
        .op = .@"const",
        .ty = i64_ty,
        .result = bir.NO_VALUE,
        .operands = &.{},
        .data = .{ .const_data = .{ .int = 1 } },
    });
    const next = try mod.addInst(func_id, b_body, .{
        .op = .add,
        .ty = i64_ty,
        .result = bir.NO_VALUE,
        .operands = try alloc.dupe(bir.ValueId, &.{ cur_body, c1 }),
        .data = .{ .none = {} },
    });
    _ = try mod.addInst(func_id, b_body, .{
        .op = .store,
        .ty = i64_ty,
        .result = bir.NO_VALUE,
        .operands = try alloc.dupe(bir.ValueId, &.{ alloca_val, next }),
        .data = .{ .none = {} },
    });
    _ = try mod.addInst(func_id, b_body, .{
        .op = .br,
        .ty = try mod.types.voidType(),
        .result = bir.NO_VALUE,
        .operands = &.{},
        .data = .{ .block_target = b_header },
    });

    const cur_exit = try mod.addInst(func_id, b_exit, .{
        .op = .load,
        .ty = i64_ty,
        .result = bir.NO_VALUE,
        .operands = try alloc.dupe(bir.ValueId, &.{alloca_val}),
        .data = .{ .none = {} },
    });
    _ = try mod.addInst(func_id, b_exit, .{
        .op = .ret,
        .ty = i64_ty,
        .result = bir.NO_VALUE,
        .operands = try alloc.dupe(bir.ValueId, &.{cur_exit}),
        .data = .{ .none = {} },
    });

    var pm = bir.PassManager.init(alloc);
    defer pm.deinit();
    try pm.addPass(bir_mem2reg.Mem2RegPass);
    var am = bir.AnalysisManager.init(alloc, &mod);
    defer am.deinit();
    var ctx = bir.PassContext{ .module = &mod, .analysis = &am, .allocator = alloc };
    try pm.run(&ctx);

    var result = try runPipeline(alloc, &mod);
    defer result.deinit(alloc);

    try stdout.print("  MIR: {d} blocks, code: {d} bytes\n", .{
        result.mfuncs[0].blocks.items.len,
        result.code.len,
    });
    try dumpMIRInsts(stdout, &result.mfuncs[0]);

    try std.testing.expect(result.code.len > 0);

    const actual = executeCode(result.code);
    try stdout.print("  execute() returned: {d} (expected 10)\n", .{actual});
    try std.testing.expectEqual(@as(i64, 10), actual);
    try stdout.print("  PASS\n\n", .{});
}

fn testCriticalEdgePhi(alloc: std.mem.Allocator, stdout: anytype) !void {
    try stdout.writeAll("--- testCriticalEdgePhi ---\n");

    var mod = bir.Module.init(alloc);
    defer mod.deinit();

    const i64_ty = try mod.types.scalarType(.i64);
    const i1_ty = try mod.types.scalarType(.i1);
    const func_id = try mod.addFunction("main", i64_ty, .entry);

    const b_entry = try mod.addBlock(func_id, "entry");
    const b_then = try mod.addBlock(func_id, "then");
    const b_else = try mod.addBlock(func_id, "else");
    const b_other = try mod.addBlock(func_id, "other");
    const b_merge = try mod.addBlock(func_id, "merge");

    const alloca_val = try mod.addInst(func_id, b_entry, .{
        .op = .alloca,
        .ty = i64_ty,
        .result = bir.NO_VALUE,
        .operands = &.{},
        .data = .{ .none = {} },
    });
    const c10 = try mod.addInst(func_id, b_entry, .{
        .op = .@"const",
        .ty = i64_ty,
        .result = bir.NO_VALUE,
        .operands = &.{},
        .data = .{ .const_data = .{ .int = 10 } },
    });
    _ = try mod.addInst(func_id, b_entry, .{
        .op = .store,
        .ty = i64_ty,
        .result = bir.NO_VALUE,
        .operands = try alloc.dupe(bir.ValueId, &.{ alloca_val, c10 }),
        .data = .{ .none = {} },
    });
    const true_val = try mod.addInst(func_id, b_entry, .{
        .op = .@"const",
        .ty = i1_ty,
        .result = bir.NO_VALUE,
        .operands = &.{},
        .data = .{ .const_data = .{ .bool = true } },
    });
    _ = try mod.addInst(func_id, b_entry, .{
        .op = .cond_br,
        .ty = try mod.types.voidType(),
        .result = bir.NO_VALUE,
        .operands = try alloc.dupe(bir.ValueId, &.{true_val}),
        .data = .{ .cond_branch = .{ .cond = true_val, .then_block = b_then, .else_block = b_else } },
    });

    _ = try mod.addInst(func_id, b_then, .{
        .op = .br,
        .ty = try mod.types.voidType(),
        .result = bir.NO_VALUE,
        .operands = &.{},
        .data = .{ .block_target = b_merge },
    });

    const false_val = try mod.addInst(func_id, b_else, .{
        .op = .@"const",
        .ty = i1_ty,
        .result = bir.NO_VALUE,
        .operands = &.{},
        .data = .{ .const_data = .{ .bool = false } },
    });
    _ = try mod.addInst(func_id, b_else, .{
        .op = .cond_br,
        .ty = try mod.types.voidType(),
        .result = bir.NO_VALUE,
        .operands = try alloc.dupe(bir.ValueId, &.{false_val}),
        .data = .{ .cond_branch = .{ .cond = false_val, .then_block = b_merge, .else_block = b_other } },
    });

    const c20 = try mod.addInst(func_id, b_other, .{
        .op = .@"const",
        .ty = i64_ty,
        .result = bir.NO_VALUE,
        .operands = &.{},
        .data = .{ .const_data = .{ .int = 20 } },
    });
    _ = try mod.addInst(func_id, b_other, .{
        .op = .store,
        .ty = i64_ty,
        .result = bir.NO_VALUE,
        .operands = try alloc.dupe(bir.ValueId, &.{ alloca_val, c20 }),
        .data = .{ .none = {} },
    });
    _ = try mod.addInst(func_id, b_other, .{
        .op = .br,
        .ty = try mod.types.voidType(),
        .result = bir.NO_VALUE,
        .operands = &.{},
        .data = .{ .block_target = b_merge },
    });

    const loaded = try mod.addInst(func_id, b_merge, .{
        .op = .load,
        .ty = i64_ty,
        .result = bir.NO_VALUE,
        .operands = try alloc.dupe(bir.ValueId, &.{alloca_val}),
        .data = .{ .none = {} },
    });
    _ = try mod.addInst(func_id, b_merge, .{
        .op = .ret,
        .ty = i64_ty,
        .result = bir.NO_VALUE,
        .operands = try alloc.dupe(bir.ValueId, &.{loaded}),
        .data = .{ .none = {} },
    });

    var pm = bir.PassManager.init(alloc);
    defer pm.deinit();
    try pm.addPass(bir_mem2reg.Mem2RegPass);
    var am = bir.AnalysisManager.init(alloc, &mod);
    defer am.deinit();
    var ctx = bir.PassContext{ .module = &mod, .analysis = &am, .allocator = alloc };
    try pm.run(&ctx);

    var result = try runPipeline(alloc, &mod);
    defer result.deinit(alloc);

    try stdout.print("  MIR: {d} blocks, code: {d} bytes\n", .{
        result.mfuncs[0].blocks.items.len,
        result.code.len,
    });
    try dumpMIRInsts(stdout, &result.mfuncs[0]);

    try std.testing.expect(result.code.len > 0);

    const actual = executeCode(result.code);
    try stdout.print("  execute() returned: {d} (expected 10)\n", .{actual});
    try std.testing.expectEqual(@as(i64, 10), actual);
    try stdout.print("  PASS\n\n", .{});
}

fn testOptComparison(alloc: std.mem.Allocator, stdout: anytype) !void {
    try stdout.writeAll("--- testOptComparison ---\n");

    var mod = bir.Module.init(alloc);
    defer mod.deinit();

    const i64_ty = try mod.types.scalarType(.i64);
    const i1_ty = try mod.types.scalarType(.i1);
    const func_id = try mod.addFunction("main", i64_ty, .entry);
    const b0 = try mod.addBlock(func_id, "entry");

    const c5 = try mod.addInst(func_id, b0, .{
        .op = .@"const",
        .ty = i64_ty,
        .result = bir.NO_VALUE,
        .operands = &.{},
        .data = .{ .const_data = .{ .int = 5 } },
    });
    const c10 = try mod.addInst(func_id, b0, .{
        .op = .@"const",
        .ty = i64_ty,
        .result = bir.NO_VALUE,
        .operands = &.{},
        .data = .{ .const_data = .{ .int = 10 } },
    });
    const c100 = try mod.addInst(func_id, b0, .{
        .op = .@"const",
        .ty = i64_ty,
        .result = bir.NO_VALUE,
        .operands = &.{},
        .data = .{ .const_data = .{ .int = 100 } },
    });
    const c200 = try mod.addInst(func_id, b0, .{
        .op = .@"const",
        .ty = i64_ty,
        .result = bir.NO_VALUE,
        .operands = &.{},
        .data = .{ .const_data = .{ .int = 200 } },
    });
    const cmp_res = try mod.addInst(func_id, b0, .{
        .op = .lt,
        .ty = i1_ty,
        .result = bir.NO_VALUE,
        .operands = try alloc.dupe(bir.ValueId, &.{ c5, c10 }),
        .data = .{ .none = {} },
    });
    const sel_res = try mod.addInst(func_id, b0, .{
        .op = .select,
        .ty = i64_ty,
        .result = bir.NO_VALUE,
        .operands = try alloc.dupe(bir.ValueId, &.{ cmp_res, c100, c200 }),
        .data = .{ .none = {} },
    });
    _ = try mod.addInst(func_id, b0, .{
        .op = .ret,
        .ty = i64_ty,
        .result = bir.NO_VALUE,
        .operands = try alloc.dupe(bir.ValueId, &.{sel_res}),
        .data = .{ .none = {} },
    });

    var pm = bir.PassManager.init(alloc);
    defer pm.deinit();
    try pm.addPass(bir_sccp.SCCPPass);
    var am = bir.AnalysisManager.init(alloc, &mod);
    defer am.deinit();
    var ctx = bir.PassContext{ .module = &mod, .analysis = &am, .allocator = alloc };
    try pm.run(&ctx);

    {
        const func = mod.getFunction(func_id);
        const block = &func.blocks.items[0];

        const cmp_inst = &block.instrs.items[4];
        try std.testing.expect(cmp_inst.op == .@"const");
        try std.testing.expect(cmp_inst.data.const_data.bool == true);

        const sel_inst = &block.instrs.items[5];
        try std.testing.expect(sel_inst.op == .@"const");
        try std.testing.expect(sel_inst.data.const_data.int == 100);
    }

    var result = try runPipeline(alloc, &mod);
    defer result.deinit(alloc);

    try stdout.print("  MIR: {d} blocks, code: {d} bytes\n", .{
        result.mfuncs[0].blocks.items.len,
        result.code.len,
    });
    try dumpMIRInsts(stdout, &result.mfuncs[0]);

    try std.testing.expect(result.code.len > 0);

    const actual = executeCode(result.code);
    try stdout.print("  execute() returned: {d} (expected 100)\n", .{actual});
    try std.testing.expectEqual(@as(i64, 100), actual);
    try stdout.print("  PASS\n\n", .{});
}

fn testFloatArithmetic(alloc: std.mem.Allocator, stdout: anytype) !void {
    try stdout.writeAll("--- testFloatArithmetic ---\n");

    var mod = bir.Module.init(alloc);
    defer mod.deinit();

    const i64_ty = try mod.types.scalarType(.i64);
    const f64_ty = try mod.types.scalarType(.f64);
    const func_id = try mod.addFunction("main", i64_ty, .entry);
    const b0 = try mod.addBlock(func_id, "entry");

    const c5 = try mod.addInst(func_id, b0, .{
        .op = .@"const",
        .ty = i64_ty,
        .result = bir.NO_VALUE,
        .operands = &.{},
        .data = .{ .const_data = .{ .int = 5 } },
    });

    const c3 = try mod.addInst(func_id, b0, .{
        .op = .@"const",
        .ty = i64_ty,
        .result = bir.NO_VALUE,
        .operands = &.{},
        .data = .{ .const_data = .{ .int = 3 } },
    });

    const f5 = try mod.addInst(func_id, b0, .{
        .op = .sitofp,
        .ty = f64_ty,
        .result = bir.NO_VALUE,
        .operands = try alloc.dupe(bir.ValueId, &.{c5}),
        .data = .{ .cast_info = .{ .kind = .i2f, .from = i64_ty, .to = f64_ty } },
    });

    const f3 = try mod.addInst(func_id, b0, .{
        .op = .sitofp,
        .ty = f64_ty,
        .result = bir.NO_VALUE,
        .operands = try alloc.dupe(bir.ValueId, &.{c3}),
        .data = .{ .cast_info = .{ .kind = .i2f, .from = i64_ty, .to = f64_ty } },
    });

    const f8 = try mod.addInst(func_id, b0, .{
        .op = .fadd,
        .ty = f64_ty,
        .result = bir.NO_VALUE,
        .operands = try alloc.dupe(bir.ValueId, &.{ f5, f3 }),
        .data = .{ .none = {} },
    });

    const result = try mod.addInst(func_id, b0, .{
        .op = .fptosi,
        .ty = i64_ty,
        .result = bir.NO_VALUE,
        .operands = try alloc.dupe(bir.ValueId, &.{f8}),
        .data = .{ .cast_info = .{ .kind = .f2i, .from = f64_ty, .to = i64_ty } },
    });

    _ = try mod.addInst(func_id, b0, .{
        .op = .ret,
        .ty = i64_ty,
        .result = bir.NO_VALUE,
        .operands = try alloc.dupe(bir.ValueId, &.{result}),
        .data = .{ .none = {} },
    });

    var result_pipe = try runPipeline(alloc, &mod);
    defer result_pipe.deinit(alloc);

    try stdout.print("  MIR: {d} blocks, code: {d} bytes\n", .{
        result_pipe.mfuncs[0].blocks.items.len,
        result_pipe.code.len,
    });
    try dumpMIRInsts(stdout, &result_pipe.mfuncs[0]);

    try std.testing.expect(result_pipe.code.len > 0);

    const actual = executeCode(result_pipe.code);
    try stdout.print("  execute() returned: {d} (expected 8)\n", .{actual});
    try std.testing.expectEqual(@as(i64, 8), actual);
    try stdout.print("  PASS\n\n", .{});
}

fn testFloatMulDiv(alloc: std.mem.Allocator, stdout: anytype) !void {
    try stdout.writeAll("--- testFloatMulDiv ---\n");

    var mod = bir.Module.init(alloc);
    defer mod.deinit();

    const i64_ty = try mod.types.scalarType(.i64);
    const f64_ty = try mod.types.scalarType(.f64);
    const func_id = try mod.addFunction("main", i64_ty, .entry);
    const b0 = try mod.addBlock(func_id, "entry");

    const c6 = try mod.addInst(func_id, b0, .{
        .op = .@"const",
        .ty = i64_ty,
        .result = bir.NO_VALUE,
        .operands = &.{},
        .data = .{ .const_data = .{ .int = 6 } },
    });
    const c2 = try mod.addInst(func_id, b0, .{
        .op = .@"const",
        .ty = i64_ty,
        .result = bir.NO_VALUE,
        .operands = &.{},
        .data = .{ .const_data = .{ .int = 2 } },
    });
    const f6 = try mod.addInst(func_id, b0, .{
        .op = .sitofp,
        .ty = f64_ty,
        .result = bir.NO_VALUE,
        .operands = try alloc.dupe(bir.ValueId, &.{c6}),
        .data = .{ .cast_info = .{ .kind = .i2f, .from = i64_ty, .to = f64_ty } },
    });
    const f2 = try mod.addInst(func_id, b0, .{
        .op = .sitofp,
        .ty = f64_ty,
        .result = bir.NO_VALUE,
        .operands = try alloc.dupe(bir.ValueId, &.{c2}),
        .data = .{ .cast_info = .{ .kind = .i2f, .from = i64_ty, .to = f64_ty } },
    });

    const f12 = try mod.addInst(func_id, b0, .{
        .op = .fmul,
        .ty = f64_ty,
        .result = bir.NO_VALUE,
        .operands = try alloc.dupe(bir.ValueId, &.{ f6, f2 }),
        .data = .{ .none = {} },
    });

    const f6div = try mod.addInst(func_id, b0, .{
        .op = .fdiv,
        .ty = f64_ty,
        .result = bir.NO_VALUE,
        .operands = try alloc.dupe(bir.ValueId, &.{ f12, f2 }),
        .data = .{ .none = {} },
    });
    const result = try mod.addInst(func_id, b0, .{
        .op = .fptosi,
        .ty = i64_ty,
        .result = bir.NO_VALUE,
        .operands = try alloc.dupe(bir.ValueId, &.{f6div}),
        .data = .{ .cast_info = .{ .kind = .f2i, .from = f64_ty, .to = i64_ty } },
    });
    _ = try mod.addInst(func_id, b0, .{
        .op = .ret,
        .ty = i64_ty,
        .result = bir.NO_VALUE,
        .operands = try alloc.dupe(bir.ValueId, &.{result}),
        .data = .{ .none = {} },
    });

    var result_pipe = try runPipeline(alloc, &mod);
    defer result_pipe.deinit(alloc);

    try stdout.print("  MIR: {d} blocks, code: {d} bytes\n", .{
        result_pipe.mfuncs[0].blocks.items.len,
        result_pipe.code.len,
    });
    try dumpMIRInsts(stdout, &result_pipe.mfuncs[0]);

    try std.testing.expect(result_pipe.code.len > 0);

    const actual = executeCode(result_pipe.code);
    try stdout.print("  execute() returned: {d} (expected 6)\n", .{actual});
    try std.testing.expectEqual(@as(i64, 6), actual);
    try stdout.print("  PASS\n\n", .{});
}
