const std = @import("std");
const ast = @import("../../frontend/ast.zig");
const hir_arena_mod = @import("../../frontend/hir/arena.zig");
const ids = @import("../../frontend/foundation/ids/ids.zig");
const bir_mod = @import("../../middle/bir/bir.zig");

pub fn hasStateItems(arena: *const hir_arena_mod.HirArena) bool {
    for (arena.items.items) |item| {
        if (item.kind == .state_item) return true;
    }
    return false;
}

fn planFnName(allocator: std.mem.Allocator, state_name: []const u8, suffix: []const u8) ![]const u8 {
    return std.fmt.allocPrint(allocator, "__plan_state_{s}_{s}", .{ state_name, suffix });
}

fn appendPlanFunction(
    arena: *hir_arena_mod.HirArena,
    span: hir_arena_mod.HirArena.SourceSpan,
    name: []const u8,
    body: ids.BodyId,
) !void {
    const owned_name = try arena.allocator().dupe(u8, name);
    try arena.items.append(.{
        .span = span,
        .kind = .{ .fn_decl = .{
            .name = .new(0),
            .name_bytes = owned_name,
            .def_id = .new(0),
            .params = &.{},
            .return_type = .{ .index = std.math.maxInt(u32) },
            .body = body,
            .visibility = .public,
        } },
    });
}

pub fn addEntryFunctions(arena: *hir_arena_mod.HirArena, program: *const ast.ProgramNode) !void {
    var state_idx: usize = 0;
    var item_idx: usize = 0;
    while (item_idx < arena.items.items.len) : (item_idx += 1) {
        if (arena.items.items[item_idx].kind != .state_item) continue;
        if (state_idx >= program.plan.states.items.len) break;

        const item = arena.items.items[item_idx];
        const state = item.kind.state_item;
        const state_def = &program.plan.states.items[state_idx];
        state_idx += 1;

        if (state.entry) |body| {
            const name = try planFnName(arena.allocator(), state_def.name, "entry");
            try appendPlanFunction(arena, item.span, name, body);
        }
        if (state.exit) |body| {
            const name = try planFnName(arena.allocator(), state_def.name, "exit");
            try appendPlanFunction(arena, item.span, name, body);
        }
    }
}

fn stateIndexByName(states: []const ast.StateDefNode, name: []const u8) ?usize {
    for (states, 0..) |state, i| {
        if (std.mem.eql(u8, state.name, name)) return i;
    }
    return null;
}

fn resolveTarget(states: []const ast.StateDefNode, current: usize, transition: *const ast.TransitionNode) ?usize {
    if (std.mem.eql(u8, transition.target, "Self")) return current;
    return stateIndexByName(states, transition.target);
}

fn initialStateIndex(program: *const ast.ProgramNode) usize {
    if (program.plan.initial_state) |name| {
        if (stateIndexByName(program.plan.states.items, name)) |idx| return idx;
    }
    return 0;
}

fn hasBody(body: ?[]const u8) bool {
    const text = body orelse return false;
    return std.mem.trim(u8, text, " \t\r\n").len > 0;
}

fn findTransition(state: *const ast.StateDefNode, event_name: []const u8) ?*const ast.TransitionNode {
    for (state.transitions.items) |*t| {
        if (t.is_always) continue;
        const name = t.event_name orelse continue;
        if (std.mem.eql(u8, name, event_name)) return t;
    }
    for (state.transitions.items) |*t| {
        if (t.is_always) return t;
    }
    return null;
}

fn emitVoidCall(
    module: *bir_mod.Module,
    func_id: bir_mod.FunctionId,
    block_id: bir_mod.BlockId,
    name: []const u8,
    void_ty: bir_mod.TypeId,
) !void {
    const owned = try module.allocator.dupe(u8, name);
    _ = try module.addInst(func_id, block_id, .{
        .op = .call,
        .ty = void_ty,
        .result = bir_mod.NO_VALUE,
        .operands = &.{},
        .data = .{ .named_call = .{ .name = owned, .args = &.{} } },
    });
}

fn emitStateHook(
    module: *bir_mod.Module,
    func_id: bir_mod.FunctionId,
    block_id: bir_mod.BlockId,
    state: *const ast.StateDefNode,
    suffix: []const u8,
    void_ty: bir_mod.TypeId,
) !void {
    const body = if (std.mem.eql(u8, suffix, "entry")) state.enter_body else state.exit_body;
    if (!hasBody(body)) return;
    const name = try planFnName(module.allocator, state.name, suffix);
    defer module.allocator.free(name);
    try emitVoidCall(module, func_id, block_id, name, void_ty);
}

pub fn createRuntimeMain(bir_module: *bir_mod.Module, program: *const ast.ProgramNode) !void {
    const states = program.plan.states.items;
    if (states.len == 0) return;

    const void_ty = try bir_module.types.voidType();
    const main_id = try bir_module.addFunction("main", void_ty, .entry);
    bir_module.entry_point = main_id;

    const entry_block = try bir_module.addBlock(main_id, "entry");

    var current = initialStateIndex(program);
    try emitStateHook(bir_module, main_id, entry_block, &states[current], "entry", void_ty);

    for (program.plan.fire_events.items) |event_name| {
        const transition = findTransition(&states[current], event_name) orelse continue;
        const target = resolveTarget(states, current, transition) orelse continue;

        const previous = current;
        if (target != previous) {
            try emitStateHook(bir_module, main_id, entry_block, &states[previous], "exit", void_ty);
        }
        current = target;
        if (target != previous) {
            try emitStateHook(bir_module, main_id, entry_block, &states[current], "entry", void_ty);
        }
    }

    _ = try bir_module.addInst(main_id, entry_block, .{
        .op = .ret,
        .ty = void_ty,
        .result = bir_mod.NO_VALUE,
        .operands = &.{},
        .data = .none,
    });
}
