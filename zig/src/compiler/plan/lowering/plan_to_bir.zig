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

fn appendPlanFunctionTyped(
    arena: *hir_arena_mod.HirArena,
    span: hir_arena_mod.HirArena.SourceSpan,
    name: []const u8,
    body: ids.BodyId,
    ret_ty: ids.TypeId,
) !void {
    const owned_name = try arena.allocator().dupe(u8, name);
    try arena.items.append(.{
        .span = span,
        .kind = .{ .fn_decl = .{
            .name = .new(0),
            .name_bytes = owned_name,
            .def_id = .new(0),
            .params = &.{},
            .return_type = ret_ty,
            .body = body,
            .visibility = .public,
        } },
    });
}

fn appendPlanFunction(
    arena: *hir_arena_mod.HirArena,
    span: hir_arena_mod.HirArena.SourceSpan,
    name: []const u8,
    body: ids.BodyId,
) !void {
    try appendPlanFunctionTyped(arena, span, name, body, .{ .index = std.math.maxInt(u32) });
}

fn findOrAddBoolType(arena: *hir_arena_mod.HirArena) ids.TypeId {
    for (arena.types.items, 0..) |ty, i| {
        switch (ty) {
            .builtin => |b| {
                if (b.kind == .bool) return ids.TypeId.new(@intCast(i));
            },
            else => {},
        }
    }
    return arena.addType(.{ .builtin = .{ .kind = .bool } });
}

fn planGuardFnName(allocator: std.mem.Allocator, state_name: []const u8, index: usize) ![]const u8 {
    return std.fmt.allocPrint(allocator, "__plan_guard_{s}_{d}", .{ state_name, index });
}

fn planTransitionFnName(allocator: std.mem.Allocator, state_name: []const u8, index: usize) ![]const u8 {
    return std.fmt.allocPrint(allocator, "__plan_transition_{s}_{d}", .{ state_name, index });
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

        const bool_ty = findOrAddBoolType(arena);
        for (state.transitions, 0..) |transition, transition_idx| {
            if (transition.guard_body) |body| {
                const name = try planGuardFnName(arena.allocator(), state_def.name, transition_idx);
                try appendPlanFunctionTyped(arena, item.span, name, body, bool_ty);
            }
            if (transition.body) |body| {
                const name = try planTransitionFnName(arena.allocator(), state_def.name, transition_idx);
                try appendPlanFunction(arena, item.span, name, body);
            }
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

fn findTransitionIndex(state: *const ast.StateDefNode, event_name: []const u8) ?usize {
    for (state.transitions.items, 0..) |t, i| {
        if (t.is_always) continue;
        const name = t.event_name orelse continue;
        if (std.mem.eql(u8, name, event_name)) return i;
    }
    for (state.transitions.items, 0..) |t, i| {
        if (t.is_always) return i;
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

fn emitResultCall(
    module: *bir_mod.Module,
    func_id: bir_mod.FunctionId,
    block_id: bir_mod.BlockId,
    name: []const u8,
    ret_ty: bir_mod.TypeId,
) !bir_mod.ValueId {
    const owned = try module.allocator.dupe(u8, name);
    return module.addInst(func_id, block_id, .{
        .op = .call,
        .ty = ret_ty,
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

fn emitTransitionBody(
    module: *bir_mod.Module,
    func_id: bir_mod.FunctionId,
    block_id: bir_mod.BlockId,
    state: *const ast.StateDefNode,
    transition_index: usize,
    transition: *const ast.TransitionNode,
    void_ty: bir_mod.TypeId,
) !void {
    if (!hasBody(transition.body)) return;
    const name = try planTransitionFnName(module.allocator, state.name, transition_index);
    defer module.allocator.free(name);
    try emitVoidCall(module, func_id, block_id, name, void_ty);
}

fn emitBranch(
    module: *bir_mod.Module,
    func_id: bir_mod.FunctionId,
    block_id: bir_mod.BlockId,
    target: bir_mod.BlockId,
    void_ty: bir_mod.TypeId,
) !void {
    _ = try module.addInst(func_id, block_id, .{
        .op = .br,
        .ty = void_ty,
        .result = bir_mod.NO_VALUE,
        .operands = &.{},
        .data = .{ .block_target = target },
    });
}

fn emitCondBranch(
    module: *bir_mod.Module,
    func_id: bir_mod.FunctionId,
    block_id: bir_mod.BlockId,
    cond: bir_mod.ValueId,
    then_block: bir_mod.BlockId,
    else_block: bir_mod.BlockId,
    void_ty: bir_mod.TypeId,
) !void {
    _ = try module.addInst(func_id, block_id, .{
        .op = .cond_br,
        .ty = void_ty,
        .result = bir_mod.NO_VALUE,
        .operands = &.{},
        .data = .{ .cond_branch = .{
            .cond = cond,
            .then_block = then_block,
            .else_block = else_block,
        } },
    });
}

fn emitConstInt(module: *bir_mod.Module, func_id: bir_mod.FunctionId, block_id: bir_mod.BlockId, ty: bir_mod.TypeId, value: i64) !bir_mod.ValueId {
    return module.addInst(func_id, block_id, .{
        .op = .@"const",
        .ty = ty,
        .result = bir_mod.NO_VALUE,
        .operands = &.{},
        .data = .{ .const_data = .{ .int = value } },
    });
}

fn emitLoad(
    module: *bir_mod.Module,
    func_id: bir_mod.FunctionId,
    block_id: bir_mod.BlockId,
    ty: bir_mod.TypeId,
    ptr: bir_mod.ValueId,
) !bir_mod.ValueId {
    return module.addInst(func_id, block_id, .{
        .op = .load,
        .ty = ty,
        .result = bir_mod.NO_VALUE,
        .operands = try module.allocator.dupe(bir_mod.ValueId, &.{ptr}),
        .data = .none,
    });
}

fn emitStore(
    module: *bir_mod.Module,
    func_id: bir_mod.FunctionId,
    block_id: bir_mod.BlockId,
    ty: bir_mod.TypeId,
    ptr: bir_mod.ValueId,
    value: bir_mod.ValueId,
) !void {
    _ = try module.addInst(func_id, block_id, .{
        .op = .store,
        .ty = ty,
        .result = bir_mod.NO_VALUE,
        .operands = try module.allocator.dupe(bir_mod.ValueId, &.{ ptr, value }),
        .data = .none,
    });
}

fn emitTransitionActions(
    module: *bir_mod.Module,
    main_id: bir_mod.FunctionId,
    block_id: bir_mod.BlockId,
    states: []const ast.StateDefNode,
    source: usize,
    transition_index: usize,
    transition: *const ast.TransitionNode,
    target: usize,
    done_block: bir_mod.BlockId,
    state_slot: bir_mod.ValueId,
    void_ty: bir_mod.TypeId,
    i32_ty: bir_mod.TypeId,
    bool_ty: bir_mod.TypeId,
    block_seq: *usize,
) !void {
    var action_block = block_id;

    if (hasBody(transition.guard)) {
        const guard_name = try planGuardFnName(module.allocator, states[source].name, transition_index);
        const cond = try emitResultCall(module, main_id, block_id, guard_name, bool_ty);

        const body_name = try std.fmt.allocPrint(module.allocator, "guard_body_{d}", .{block_seq.*});
        block_seq.* += 1;
        const guard_body_block = try module.addBlock(main_id, body_name);

        try emitCondBranch(module, main_id, block_id, cond, guard_body_block, done_block, void_ty);
        action_block = guard_body_block;
    }

    if (target != source) {
        try emitStateHook(module, main_id, action_block, &states[source], "exit", void_ty);
    }
    try emitTransitionBody(module, main_id, action_block, &states[source], transition_index, transition, void_ty);

    const target_value = try emitConstInt(module, main_id, action_block, i32_ty, @intCast(target));
    try emitStore(module, main_id, action_block, i32_ty, state_slot, target_value);

    if (target != source) {
        try emitStateHook(module, main_id, action_block, &states[target], "entry", void_ty);
    }

    try emitBranch(module, main_id, action_block, done_block, void_ty);
}

pub fn createRuntimeMain(bir_module: *bir_mod.Module, program: *const ast.ProgramNode) !void {
    const states = program.plan.states.items;
    if (states.len == 0) return;

    const void_ty = try bir_module.types.voidType();
    const bool_ty = try bir_module.types.scalarType(.i1);
    const i32_ty = try bir_module.types.scalarType(.i32);
    const i32_ptr_ty = try bir_module.types.pointerType(i32_ty, .generic);
    const main_id = try bir_module.addFunction("main", void_ty, .entry);
    bir_module.entry_point = main_id;

    const entry_block = try bir_module.addBlock(main_id, "entry");
    var current_block = entry_block;

    const state_slot = try bir_module.addInst(main_id, entry_block, .{
        .op = .alloca,
        .ty = i32_ptr_ty,
        .result = bir_mod.NO_VALUE,
        .operands = &.{},
        .data = .none,
    });
    const initial_value = try emitConstInt(bir_module, main_id, entry_block, i32_ty, @intCast(initialStateIndex(program)));
    try emitStore(bir_module, main_id, entry_block, i32_ty, state_slot, initial_value);

    try emitStateHook(bir_module, main_id, entry_block, &states[initialStateIndex(program)], "entry", void_ty);

    var block_seq: usize = 0;
    for (program.plan.fire_events.items) |event_name| {
        var has_candidates = false;
        for (states) |*state| {
            if (findTransitionIndex(state, event_name) != null) {
                has_candidates = true;
                break;
            }
        }
        if (!has_candidates) continue;

        const done_name = try std.fmt.allocPrint(bir_module.allocator, "event_done_{d}", .{block_seq});
        block_seq += 1;
        const done_block = try bir_module.addBlock(main_id, done_name);

        var dispatch_block = current_block;
        for (states, 0..) |*state, source| {
            const transition_index = findTransitionIndex(state, event_name) orelse continue;
            const transition = &state.transitions.items[transition_index];
            const target = resolveTarget(states, source, transition) orelse continue;

            const match_name = try std.fmt.allocPrint(bir_module.allocator, "event_match_{d}", .{block_seq});
            block_seq += 1;
            const match_block = try bir_module.addBlock(main_id, match_name);

            const next_name = try std.fmt.allocPrint(bir_module.allocator, "event_check_{d}", .{block_seq});
            block_seq += 1;
            const next_block = try bir_module.addBlock(main_id, next_name);

            const state_value = try emitLoad(bir_module, main_id, dispatch_block, i32_ty, state_slot);
            const index_value = try emitConstInt(bir_module, main_id, dispatch_block, i32_ty, @intCast(source));
            const same_state = try bir_module.addInst(main_id, dispatch_block, .{
                .op = .eq,
                .ty = bool_ty,
                .result = bir_mod.NO_VALUE,
                .operands = try bir_module.allocator.dupe(bir_mod.ValueId, &.{ state_value, index_value }),
                .data = .none,
            });
            try emitCondBranch(bir_module, main_id, dispatch_block, same_state, match_block, next_block, void_ty);

            try emitTransitionActions(
                bir_module,
                main_id,
                match_block,
                states,
                source,
                transition_index,
                transition,
                target,
                done_block,
                state_slot,
                void_ty,
                i32_ty,
                bool_ty,
                &block_seq,
            );

            dispatch_block = next_block;
        }

        try emitBranch(bir_module, main_id, dispatch_block, done_block, void_ty);
        current_block = done_block;
    }

    _ = try bir_module.addInst(main_id, current_block, .{
        .op = .ret,
        .ty = void_ty,
        .result = bir_mod.NO_VALUE,
        .operands = &.{},
        .data = .none,
    });
}
