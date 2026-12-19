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

const HirItemKind = hir_arena_mod.HirItem.HirItemKind;

fn addPointerType(arena: *hir_arena_mod.HirArena, pointee: ids.TypeId) ids.TypeId {
    return arena.addType(.{ .pointer = .{ .mutable = true, .pointee = pointee } });
}

fn buildStateParams(arena: *hir_arena_mod.HirArena, state: HirItemKind.StateItem) ![]const HirItemKind.Param {
    const params = try arena.allocator().alloc(HirItemKind.Param, state.fields.len);
    for (state.fields, 0..) |field, i| {
        params[i] = .{
            .name = field.name,
            .def_id = field.def_id,
            .ty = addPointerType(arena, field.ty),
            .span = .{ .file_id = 0, .start = 0, .end = 0 },
        };
    }
    return params;
}

fn appendPlanFunctionTyped(
    arena: *hir_arena_mod.HirArena,
    span: hir_arena_mod.HirArena.SourceSpan,
    name: []const u8,
    params: []const HirItemKind.Param,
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
            .params = params,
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
    params: []const HirItemKind.Param,
    body: ids.BodyId,
) !void {
    try appendPlanFunctionTyped(arena, span, name, params, body, .{ .index = std.math.maxInt(u32) });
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

        const params = try buildStateParams(arena, state);

        if (state.entry) |body| {
            const name = try planFnName(arena.allocator(), state_def.name, "entry");
            try appendPlanFunction(arena, item.span, name, params, body);
        }
        if (state.exit) |body| {
            const name = try planFnName(arena.allocator(), state_def.name, "exit");
            try appendPlanFunction(arena, item.span, name, params, body);
        }

        const bool_ty = findOrAddBoolType(arena);
        for (state.transitions, 0..) |transition, transition_idx| {
            if (transition.guard_body) |body| {
                const name = try planGuardFnName(arena.allocator(), state_def.name, transition_idx);
                try appendPlanFunctionTyped(arena, item.span, name, params, body, bool_ty);
            }
            if (transition.body) |body| {
                const name = try planTransitionFnName(arena.allocator(), state_def.name, transition_idx);
                try appendPlanFunction(arena, item.span, name, params, body);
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
    return null;
}

fn findAlwaysIndex(state: *const ast.StateDefNode) ?usize {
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
    args: []const bir_mod.ValueId,
    void_ty: bir_mod.TypeId,
) !void {
    const owned = try module.allocator.dupe(u8, name);
    const owned_args = try module.allocator.dupe(bir_mod.ValueId, args);
    _ = try module.addInst(func_id, block_id, .{
        .op = .call,
        .ty = void_ty,
        .result = bir_mod.NO_VALUE,
        .operands = &.{},
        .data = .{ .named_call = .{ .name = owned, .args = owned_args } },
    });
}

fn emitResultCall(
    module: *bir_mod.Module,
    func_id: bir_mod.FunctionId,
    block_id: bir_mod.BlockId,
    name: []const u8,
    args: []const bir_mod.ValueId,
    ret_ty: bir_mod.TypeId,
) !bir_mod.ValueId {
    const owned = try module.allocator.dupe(u8, name);
    const owned_args = try module.allocator.dupe(bir_mod.ValueId, args);
    return module.addInst(func_id, block_id, .{
        .op = .call,
        .ty = ret_ty,
        .result = bir_mod.NO_VALUE,
        .operands = &.{},
        .data = .{ .named_call = .{ .name = owned, .args = owned_args } },
    });
}

fn emitStateHook(
    module: *bir_mod.Module,
    func_id: bir_mod.FunctionId,
    block_id: bir_mod.BlockId,
    state: *const ast.StateDefNode,
    suffix: []const u8,
    args: []const bir_mod.ValueId,
    void_ty: bir_mod.TypeId,
) !void {
    const body = if (std.mem.eql(u8, suffix, "entry")) state.enter_body else state.exit_body;
    if (!hasBody(body)) return;
    const name = try planFnName(module.allocator, state.name, suffix);
    defer module.allocator.free(name);
    try emitVoidCall(module, func_id, block_id, name, args, void_ty);
}

fn emitTransitionBody(
    module: *bir_mod.Module,
    func_id: bir_mod.FunctionId,
    block_id: bir_mod.BlockId,
    state: *const ast.StateDefNode,
    transition_index: usize,
    transition: *const ast.TransitionNode,
    args: []const bir_mod.ValueId,
    void_ty: bir_mod.TypeId,
) !void {
    if (!hasBody(transition.body)) return;
    const name = try planTransitionFnName(module.allocator, state.name, transition_index);
    defer module.allocator.free(name);
    try emitVoidCall(module, func_id, block_id, name, args, void_ty);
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

const DispatchContext = struct {
    module: *bir_mod.Module,
    main_id: bir_mod.FunctionId,
    states: []const ast.StateDefNode,
    state_slot: bir_mod.ValueId,
    slot_offsets: []const usize,
    slots: []const bir_mod.ValueId,
    void_ty: bir_mod.TypeId,
    i32_ty: bir_mod.TypeId,
    bool_ty: bir_mod.TypeId,
    block_seq: *usize,

    fn argsFor(self: *const DispatchContext, idx: usize) []const bir_mod.ValueId {
        return stateArgs(self.slot_offsets, self.slots, idx);
    }
};

fn emitTransitionActions(
    ctx: *const DispatchContext,
    block_id: bir_mod.BlockId,
    source: usize,
    transition_index: usize,
    transition: *const ast.TransitionNode,
    target: usize,
    done_block: bir_mod.BlockId,
    guard_fail_block: bir_mod.BlockId,
    settle_after: bool,
) anyerror!void {
    const module = ctx.module;
    const main_id = ctx.main_id;
    var action_block = block_id;

    if (hasBody(transition.guard)) {
        const guard_name = try planGuardFnName(module.allocator, ctx.states[source].name, transition_index);
        const cond = try emitResultCall(module, main_id, block_id, guard_name, ctx.argsFor(source), ctx.bool_ty);

        const body_name = try std.fmt.allocPrint(module.allocator, "guard_body_{d}", .{ctx.block_seq.*});
        ctx.block_seq.* += 1;
        const guard_body_block = try module.addBlock(main_id, body_name);

        try emitCondBranch(module, main_id, block_id, cond, guard_body_block, guard_fail_block, ctx.void_ty);
        action_block = guard_body_block;
    }

    if (target != source) {
        try emitStateHook(module, main_id, action_block, &ctx.states[source], "exit", ctx.argsFor(source), ctx.void_ty);
    }
    try emitTransitionBody(module, main_id, action_block, &ctx.states[source], transition_index, transition, ctx.argsFor(source), ctx.void_ty);

    const target_value = try emitConstInt(module, main_id, action_block, ctx.i32_ty, @intCast(target));
    try emitStore(module, main_id, action_block, ctx.i32_ty, ctx.state_slot, target_value);

    if (target != source) {
        try emitStateHook(module, main_id, action_block, &ctx.states[target], "entry", ctx.argsFor(target), ctx.void_ty);
    }

    if (settle_after) {
        const visited = try module.allocator.alloc(?bir_mod.BlockId, ctx.states.len);
        defer module.allocator.free(visited);
        @memset(visited, null);
        try emitSettleChain(ctx, action_block, target, done_block, visited);
        return;
    }

    try emitBranch(module, main_id, action_block, done_block, ctx.void_ty);
}

/// Emits the settlement chain for `always` transitions: after entering
/// `entered`, check its unconditional transition, run it when the guard passes,
/// and repeat for the new state. Cycles branch back to an already emitted check
/// block, so the guard is re-evaluated instead of unrolling forever.
fn emitSettleChain(
    ctx: *const DispatchContext,
    block_id: bir_mod.BlockId,
    entered: usize,
    done_block: bir_mod.BlockId,
    visited: []?bir_mod.BlockId,
) anyerror!void {
    const module = ctx.module;
    const main_id = ctx.main_id;

    if (visited[entered]) |check_block| {
        try emitBranch(module, main_id, block_id, check_block, ctx.void_ty);
        return;
    }

    const transition_index = findAlwaysIndex(&ctx.states[entered]) orelse {
        try emitBranch(module, main_id, block_id, done_block, ctx.void_ty);
        return;
    };
    const transition = &ctx.states[entered].transitions.items[transition_index];
    const target = resolveTarget(ctx.states, entered, transition) orelse {
        try emitBranch(module, main_id, block_id, done_block, ctx.void_ty);
        return;
    };

    const check_name = try std.fmt.allocPrint(module.allocator, "always_check_{d}", .{ctx.block_seq.*});
    ctx.block_seq.* += 1;
    const check_block = try module.addBlock(main_id, check_name);
    visited[entered] = check_block;
    try emitBranch(module, main_id, block_id, check_block, ctx.void_ty);

    const cont_name = try std.fmt.allocPrint(module.allocator, "always_next_{d}", .{ctx.block_seq.*});
    ctx.block_seq.* += 1;
    const cont_block = try module.addBlock(main_id, cont_name);

    try emitTransitionActions(ctx, check_block, entered, transition_index, transition, target, cont_block, done_block, false);
    try emitSettleChain(ctx, cont_block, target, done_block, visited);
}

fn stateArgs(offsets: []const usize, slots: []const bir_mod.ValueId, idx: usize) []const bir_mod.ValueId {
    if (idx + 1 >= offsets.len) return &.{};
    return slots[offsets[idx]..offsets[idx + 1]];
}

fn astTypeToBir(module: *bir_mod.Module, type_name: ?[]const u8) !bir_mod.TypeId {
    const raw = type_name orelse return module.types.scalarType(.i64);
    const name = std.mem.trim(u8, raw, " \t\r\n");
    if (std.mem.eql(u8, name, "bool")) return module.types.scalarType(.i1);
    if (std.mem.eql(u8, name, "u8")) return module.types.scalarType(.u8);
    if (std.mem.eql(u8, name, "u32")) return module.types.scalarType(.u32);
    if (std.mem.eql(u8, name, "u64")) return module.types.scalarType(.u64);
    if (std.mem.eql(u8, name, "i32")) return module.types.scalarType(.i32);
    if (std.mem.eql(u8, name, "f64")) return module.types.scalarType(.f64);
    return module.types.scalarType(.i64);
}

fn parseStateVarDefault(default_text: ?[]const u8) i64 {
    const text = default_text orelse return 0;
    const t = std.mem.trim(u8, text, " \t\r\n");
    if (t.len == 0) return 0;
    if (std.mem.eql(u8, t, "true")) return 1;
    if (std.mem.eql(u8, t, "false")) return 0;
    return std.fmt.parseInt(i64, t, 10) catch 0;
}

fn hasEventCandidates(states: []const ast.StateDefNode, event_name: []const u8) bool {
    for (states) |*state| {
        if (findTransitionIndex(state, event_name) != null) return true;
    }
    return false;
}

fn emitConstString(
    module: *bir_mod.Module,
    func_id: bir_mod.FunctionId,
    block_id: bir_mod.BlockId,
    text: []const u8,
) !bir_mod.ValueId {
    const ptr_ty = try module.types.pointerType(0, .generic);
    const owned = try module.allocator.dupe(u8, text);
    return module.addInst(func_id, block_id, .{
        .op = .@"const",
        .ty = ptr_ty,
        .result = bir_mod.NO_VALUE,
        .operands = &.{},
        .data = .{ .string = owned },
    });
}

/// Emits the compile-time dispatch chain for one event: for every state that
/// handles `event_name`, compare the runtime state slot and jump to the
/// matching transition. All paths converge on `done_block`.
fn emitEventDispatch(
    ctx: *const DispatchContext,
    block_id: bir_mod.BlockId,
    event_name: []const u8,
    done_block: bir_mod.BlockId,
) !void {
    const module = ctx.module;
    var dispatch_block = block_id;

    for (ctx.states, 0..) |*state, source| {
        if (findTransitionIndex(state, event_name) == null) continue;

        const match_name = try std.fmt.allocPrint(module.allocator, "event_match_{d}", .{ctx.block_seq.*});
        ctx.block_seq.* += 1;
        const match_block = try module.addBlock(ctx.main_id, match_name);

        const next_name = try std.fmt.allocPrint(module.allocator, "event_check_{d}", .{ctx.block_seq.*});
        ctx.block_seq.* += 1;
        const next_block = try module.addBlock(ctx.main_id, next_name);

        const state_value = try emitLoad(module, ctx.main_id, dispatch_block, ctx.i32_ty, ctx.state_slot);
        const index_value = try emitConstInt(module, ctx.main_id, dispatch_block, ctx.i32_ty, @intCast(source));
        const same_state = try module.addInst(ctx.main_id, dispatch_block, .{
            .op = .eq,
            .ty = ctx.bool_ty,
            .result = bir_mod.NO_VALUE,
            .operands = try module.allocator.dupe(bir_mod.ValueId, &.{ state_value, index_value }),
            .data = .none,
        });
        try emitCondBranch(module, ctx.main_id, dispatch_block, same_state, match_block, next_block, ctx.void_ty);

        // Handlers for one event are tried in declaration order: guarded ones
        // fall through to the next handler, and the first unguarded one always
        // wins.
        var chain_block = match_block;
        var unconditional = false;
        for (state.transitions.items, 0..) |*transition, transition_index| {
            if (transition.is_always) continue;
            const name = transition.event_name orelse continue;
            if (!std.mem.eql(u8, name, event_name)) continue;
            const target = resolveTarget(ctx.states, source, transition) orelse continue;

            if (hasBody(transition.guard)) {
                const fail_name = try std.fmt.allocPrint(module.allocator, "event_guard_next_{d}", .{ctx.block_seq.*});
                ctx.block_seq.* += 1;
                const fail_block = try module.addBlock(ctx.main_id, fail_name);
                try emitTransitionActions(
                    ctx,
                    chain_block,
                    source,
                    transition_index,
                    transition,
                    target,
                    done_block,
                    fail_block,
                    true,
                );
                chain_block = fail_block;
                continue;
            }

            try emitTransitionActions(
                ctx,
                chain_block,
                source,
                transition_index,
                transition,
                target,
                done_block,
                done_block,
                true,
            );
            unconditional = true;
            break;
        }

        if (!unconditional) {
            try emitBranch(module, ctx.main_id, chain_block, next_block, ctx.void_ty);
        }

        dispatch_block = next_block;
    }

    try emitBranch(module, ctx.main_id, dispatch_block, done_block, ctx.void_ty);
}

/// Collects every distinct declared event name (except the `stdin` marker).
fn collectEventNames(
    allocator: std.mem.Allocator,
    states: []const ast.StateDefNode,
) ![][]const u8 {
    var names = std.ArrayList([]const u8).init(allocator);
    for (states) |*state| {
        for (state.transitions.items) |t| {
            if (t.is_always) continue;
            const name = t.event_name orelse continue;
            if (std.mem.eql(u8, name, "stdin")) continue;
            var seen = false;
            for (names.items) |existing| {
                if (std.mem.eql(u8, existing, name)) {
                    seen = true;
                    break;
                }
            }
            if (!seen) try names.append(name);
        }
    }
    return names.toOwnedSlice();
}

/// Emits a blocking event loop that reads one line per iteration and dispatches
/// it to the matching transition. Unknown lines are ignored; end of input ends
/// the loop.
fn emitStdinLoop(
    ctx: *const DispatchContext,
    current_block: bir_mod.BlockId,
) !bir_mod.BlockId {
    const module = ctx.module;
    const allocator = module.allocator;

    const u8_ty = try module.types.scalarType(.u8);
    const i64_ty = try module.types.scalarType(.i64);
    const buf_ty = try module.types.arrayType(u8_ty, 256);

    const buf = try module.addInst(ctx.main_id, current_block, .{
        .op = .alloca,
        .ty = buf_ty,
        .result = bir_mod.NO_VALUE,
        .operands = &.{},
        .data = .none,
    });
    const buf_size = try emitConstInt(module, ctx.main_id, current_block, i64_ty, 256);

    const loop_name = try std.fmt.allocPrint(allocator, "stdin_loop_{d}", .{ctx.block_seq.*});
    ctx.block_seq.* += 1;
    const loop_block = try module.addBlock(ctx.main_id, loop_name);

    const exit_name = try std.fmt.allocPrint(allocator, "stdin_exit_{d}", .{ctx.block_seq.*});
    ctx.block_seq.* += 1;
    const exit_block = try module.addBlock(ctx.main_id, exit_name);

    try emitBranch(module, ctx.main_id, current_block, loop_block, ctx.void_ty);

    const len = try emitResultCall(module, ctx.main_id, loop_block, "bpc_read_line", &.{ buf, buf_size }, i64_ty);
    const eof_marker = try emitConstInt(module, ctx.main_id, loop_block, i64_ty, -1);
    const at_eof = try module.addInst(ctx.main_id, loop_block, .{
        .op = .eq,
        .ty = ctx.bool_ty,
        .result = bir_mod.NO_VALUE,
        .operands = try allocator.dupe(bir_mod.ValueId, &.{ len, eof_marker }),
        .data = .none,
    });

    const first_check_name = try std.fmt.allocPrint(allocator, "stdin_check_{d}", .{ctx.block_seq.*});
    ctx.block_seq.* += 1;
    const first_check = try module.addBlock(ctx.main_id, first_check_name);
    try emitCondBranch(module, ctx.main_id, loop_block, at_eof, exit_block, first_check, ctx.void_ty);

    var check_block = first_check;
    const event_names = try collectEventNames(allocator, ctx.states);
    defer allocator.free(event_names);

    for (event_names) |event_name| {
        if (!hasEventCandidates(ctx.states, event_name)) continue;

        const literal = try emitConstString(module, ctx.main_id, check_block, event_name);
        const eq = try emitResultCall(module, ctx.main_id, check_block, "bpc_str_equal", &.{ buf, literal }, i64_ty);
        const zero = try emitConstInt(module, ctx.main_id, check_block, i64_ty, 0);
        const matched = try module.addInst(ctx.main_id, check_block, .{
            .op = .ne,
            .ty = ctx.bool_ty,
            .result = bir_mod.NO_VALUE,
            .operands = try allocator.dupe(bir_mod.ValueId, &.{ eq, zero }),
            .data = .none,
        });

        const dispatch_name = try std.fmt.allocPrint(allocator, "stdin_dispatch_{d}", .{ctx.block_seq.*});
        ctx.block_seq.* += 1;
        const dispatch_block = try module.addBlock(ctx.main_id, dispatch_name);

        const next_name = try std.fmt.allocPrint(allocator, "stdin_next_{d}", .{ctx.block_seq.*});
        ctx.block_seq.* += 1;
        const next_check = try module.addBlock(ctx.main_id, next_name);

        try emitCondBranch(module, ctx.main_id, check_block, matched, dispatch_block, next_check, ctx.void_ty);
        try emitEventDispatch(ctx, dispatch_block, event_name, loop_block);
        check_block = next_check;
    }

    try emitBranch(module, ctx.main_id, check_block, loop_block, ctx.void_ty);
    return exit_block;
}

pub fn createRuntimeMain(bir_module: *bir_mod.Module, program: *const ast.ProgramNode) !void {
    const states = program.plan.states.items;
    if (states.len == 0) return;

    const void_ty = try bir_module.types.voidType();
    const bool_ty = try bir_module.types.scalarType(.i1);
    const i32_ty = try bir_module.types.scalarType(.i32);

    // A user `entry main` body becomes a prelude called from the generated
    // runtime main, so PLAN programs can both initialize state and run.
    var user_main_name: ?[]const u8 = null;
    for (bir_module.functions.items) |*func| {
        if (!std.mem.eql(u8, func.name, "main")) continue;
        user_main_name = try bir_module.allocator.dupe(u8, "__plan_user_main");
        func.name = user_main_name.?;
        break;
    }

    const main_id = try bir_module.addFunction("main", void_ty, .entry);
    bir_module.entry_point = main_id;

    const entry_block = try bir_module.addBlock(main_id, "entry");
    var current_block = entry_block;

    if (user_main_name) |name| {
        try emitVoidCall(bir_module, main_id, entry_block, name, &.{}, void_ty);
    }

    const state_slot = try bir_module.addInst(main_id, entry_block, .{
        .op = .alloca,
        .ty = i32_ty,
        .result = bir_mod.NO_VALUE,
        .operands = &.{},
        .data = .none,
    });
    const initial_value = try emitConstInt(bir_module, main_id, entry_block, i32_ty, @intCast(initialStateIndex(program)));
    try emitStore(bir_module, main_id, entry_block, i32_ty, state_slot, initial_value);

    var slot_offsets = try bir_module.allocator.alloc(usize, states.len + 1);
    defer bir_module.allocator.free(slot_offsets);
    var all_slots = std.ArrayList(bir_mod.ValueId).init(bir_module.allocator);
    defer all_slots.deinit();

    for (states, 0..) |*state, state_idx| {
        slot_offsets[state_idx] = all_slots.items.len;
        for (state.variables.items) |*variable| {
            const slot_ty = try astTypeToBir(bir_module, variable.type_name);
            const slot = try bir_module.addInst(main_id, entry_block, .{
                .op = .alloca,
                .ty = slot_ty,
                .result = bir_mod.NO_VALUE,
                .operands = &.{},
                .data = .none,
            });
            const default_value = try emitConstInt(bir_module, main_id, entry_block, slot_ty, parseStateVarDefault(variable.default_value));
            try emitStore(bir_module, main_id, entry_block, slot_ty, slot, default_value);
            try all_slots.append(slot);
        }
    }
    slot_offsets[states.len] = all_slots.items.len;
    const slots = all_slots.items;

    const initial_state = initialStateIndex(program);
    try emitStateHook(bir_module, main_id, entry_block, &states[initial_state], "entry", stateArgs(slot_offsets, slots, initial_state), void_ty);

    var block_seq: usize = 0;
    var dispatch_ctx = DispatchContext{
        .module = bir_module,
        .main_id = main_id,
        .states = states,
        .state_slot = state_slot,
        .slot_offsets = slot_offsets,
        .slots = slots,
        .void_ty = void_ty,
        .i32_ty = i32_ty,
        .bool_ty = bool_ty,
        .block_seq = &block_seq,
    };

    {
        const settled_name = try std.fmt.allocPrint(bir_module.allocator, "initial_settled_{d}", .{block_seq});
        block_seq += 1;
        const settled_block = try bir_module.addBlock(main_id, settled_name);
        const visited = try bir_module.allocator.alloc(?bir_mod.BlockId, states.len);
        defer bir_module.allocator.free(visited);
        @memset(visited, null);
        try emitSettleChain(&dispatch_ctx, current_block, initial_state, settled_block, visited);
        current_block = settled_block;
    }

    for (program.plan.fire_events.items) |event_name| {
        if (std.mem.eql(u8, event_name, "stdin")) {
            current_block = try emitStdinLoop(&dispatch_ctx, current_block);
            continue;
        }
        if (!hasEventCandidates(states, event_name)) continue;

        const done_name = try std.fmt.allocPrint(bir_module.allocator, "event_done_{d}", .{block_seq});
        block_seq += 1;
        const done_block = try bir_module.addBlock(main_id, done_name);

        try emitEventDispatch(&dispatch_ctx, current_block, event_name, done_block);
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
