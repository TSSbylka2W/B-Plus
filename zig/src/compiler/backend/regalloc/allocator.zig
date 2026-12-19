const std = @import("std");
const mir = @import("../mir/mir.zig");
const classes = @import("classes.zig");
const RegClass = classes.RegClass;
const liveness = @import("liveness.zig");
const LiveInterval = liveness.LiveInterval;
const IntervalList = liveness.IntervalList;
const CfgInfo = liveness.CfgInfo;

fn isDebugEnvSet(name: []const u8) bool {
    const val = std.process.getEnvVarOwned(std.heap.page_allocator, name) catch return false;
    defer std.heap.page_allocator.free(val);
    return val.len > 0;
}

pub const Remat = union(enum) {
    imm64: i64,
    zero: void,
};

pub const ConstrainedReg = struct {
    vreg: u32,
    required_reg: i16,
};

pub fn collectConstraints(
    mfunc: *const mir.MFunction,
    out: *std.ArrayList(ConstrainedReg),
) !void {
    for (mfunc.blocks.items) |*block| {
        for (block.instrs.items) |inst| {
            switch (inst) {
                .idiv => |d| {
                    if (liveness.vregOf(d.quotient) != 0) {
                        try out.append(.{ .vreg = liveness.vregOf(d.quotient), .required_reg = 0 });
                    }
                },
                else => {},
            }
        }
    }
}

pub fn applyConstraints(
    sorted: []LiveInterval,
    constraints: *const std.ArrayList(ConstrainedReg),
    regs: *std.AutoHashMap(u32, i16),
) !void {
    for (constraints.items) |c| {
        for (sorted) |*interval| {
            if (interval.vreg == c.vreg) {
                try regs.put(c.vreg, c.required_reg);
                break;
            }
        }
    }
}

pub fn linearScanSplitting(
    initial: []const LiveInterval,
    call_positions: []const usize,
    use_points: *const std.AutoHashMap(u32, std.ArrayList(usize)),
    hints: *const std.AutoHashMap(u32, u32),
    regs: *std.AutoHashMap(u32, i16),
    spills: *std.AutoHashMap(u32, i32),
    remat: *std.AutoHashMap(u32, Remat),
    remat_candidates: *const std.AutoHashMap(u32, Remat),
    constraints: *const std.ArrayList(ConstrainedReg),
    allocator: std.mem.Allocator,
) !void {
    _ = use_points;
    var reserved = std.AutoHashMap(i16, void).init(allocator);
    defer reserved.deinit();
    for (constraints.items) |c| try reserved.put(c.required_reg, {});

    var worklist = std.ArrayList(LiveInterval).init(allocator);
    defer worklist.deinit();
    for (initial) |iv| try worklist.append(iv);

    var active_gpr = std.ArrayList(LiveInterval).init(allocator);
    defer active_gpr.deinit();
    var active_xmm = std.ArrayList(LiveInterval).init(allocator);
    defer active_xmm.deinit();

    var free_gpr = std.ArrayList(i16).init(allocator);
    defer free_gpr.deinit();
    var free_xmm = std.ArrayList(i16).init(allocator);
    defer free_xmm.deinit();

    var next_spill_off: i32 = 0;

    var wi: usize = 0;
    while (wi < worklist.items.len) {
        const interval = worklist.items[wi];
        wi += 1;

        if (interval.start > interval.end) continue;
        if (interval.vreg == 0) continue;

        const active = switch (interval.reg_class) {
            .gpr64 => &active_gpr,
            .xmm => &active_xmm,
            .flags => &active_gpr,
        };
        const free_regs = switch (interval.reg_class) {
            .gpr64 => &free_gpr,
            .xmm => &free_xmm,
            .flags => &free_gpr,
        };

        if (regs.contains(interval.vreg)) continue;

        try rebuildFreeSplit(active, free_regs, regs, interval.start, interval.reg_class, &reserved);

        const pool_info = interval.reg_class.info();
        const callee_saved = pool_info.callee_saved;
        const call_spans = if (callee_saved.len > 0) liveness.spansCall(interval, call_positions) else false;
        const pool = if (call_spans) callee_saved else pool_info.available;

        var allocated = false;

        if (hints.get(interval.vreg)) |src_vreg| {
            if (regs.get(src_vreg)) |hinted_reg| {
                var dominated = false;
                if (!reserved.contains(hinted_reg) and
                    // A hinted register must still be legal for this interval:
                    // values live across a call cannot use caller-saved regs,
                    // otherwise the call silently clobbers them.
                    (!call_spans or containsReg(callee_saved, hinted_reg)))
                {
                    for (free_regs.items) |fr| {
                        if (fr == hinted_reg) {
                            dominated = true;
                            break;
                        }
                    }
                }
                if (dominated) {
                    removeReg(free_regs, hinted_reg);
                    try regs.put(interval.vreg, hinted_reg);
                    try insertSortedByEnd(active, interval);
                    allocated = true;
                }
            }
        }

        if (!allocated) {
            if (findAvailReg(free_regs, pool)) |reg| {
                removeReg(free_regs, reg);
                try regs.put(interval.vreg, reg);
                if (isDebugEnvSet("BPC_RA_DEBUG")) {
                    std.debug.print("RA   vreg {d} -> r{d} span {d}..{d} call_spans={} cls={s}\n", .{ interval.vreg, reg, interval.start, interval.end, call_spans, @tagName(interval.reg_class) });
                }
                try insertSortedByEnd(active, interval);
                allocated = true;
            }
        }

        if (!allocated) {
            var spilled_current = true;            if (findBestSpillCandidate(active, regs, &reserved)) |victim_idx| {
                const victim = active.items[victim_idx];
                // Only evict when the victim lives longer than the interval we
                // are trying to allocate; otherwise spilling the current value
                // is the better trade-off.
                if (victim.end > interval.end) {
                    if (regs.get(victim.vreg)) |victim_reg| {
                        // The victim's register is only reusable if it is legal
                        // for the current interval (caller-saved regs may not be
                        // handed to a value that stays live across a call).
                        const legal = !call_spans or containsReg(callee_saved, victim_reg);
                        if (legal) {
                            _ = regs.remove(victim.vreg);
                            if (remat_candidates.get(victim.vreg)) |r| {
                                try remat.put(victim.vreg, r);
                            } else {
                                next_spill_off -= 8;
                                try spills.put(victim.vreg, next_spill_off);
                            }
                            _ = active.orderedRemove(victim_idx);
                            try regs.put(interval.vreg, victim_reg);
                            try insertSortedByEnd(active, interval);
                            spilled_current = false;
                        }
                    }
                }
            }
            if (spilled_current) {
                if (remat_candidates.get(interval.vreg)) |r| {
                    try remat.put(interval.vreg, r);
                } else {
                    next_spill_off -= 8;
                    try spills.put(interval.vreg, next_spill_off);
                }
            }
        }
    }

    for (active_gpr.items) |act| {
        if (!regs.contains(act.vreg) and !spills.contains(act.vreg) and !remat.contains(act.vreg)) {
            if (remat_candidates.get(act.vreg)) |r| {
                try remat.put(act.vreg, r);
            } else {
                next_spill_off -= 8;
                try spills.put(act.vreg, next_spill_off);
            }
        }
    }
    for (active_xmm.items) |act| {
        if (!regs.contains(act.vreg) and !spills.contains(act.vreg) and !remat.contains(act.vreg)) {
            if (remat_candidates.get(act.vreg)) |r| {
                try remat.put(act.vreg, r);
            } else {
                next_spill_off -= 8;
                try spills.put(act.vreg, next_spill_off);
            }
        }
    }
}

fn findBestSpillCandidate(
    active: *const std.ArrayList(LiveInterval),
    regs: *const std.AutoHashMap(u32, i16),
    reserved: *const std.AutoHashMap(i16, void),
) ?usize {
    var best_idx: ?usize = null;
    var best_end: usize = 0;

    for (active.items, 0..) |act, i| {
        const reg = regs.get(act.vreg) orelse continue;
        if (reserved.contains(reg)) continue;
        if (best_idx == null or act.end > best_end) {
            best_end = act.end;
            best_idx = i;
        }
    }
    return best_idx;
}

fn rebuildFreeSplit(
    active: *std.ArrayList(LiveInterval),
    free_regs: *std.ArrayList(i16),
    regs: *const std.AutoHashMap(u32, i16),
    current_start: usize,
    reg_class: RegClass,
    reserved: *const std.AutoHashMap(i16, void),
) !void {
    free_regs.clearRetainingCapacity();
    const pool = reg_class.info().available;
    for (pool) |r| {
        if (!reserved.contains(r)) try free_regs.append(r);
    }

    var i: usize = 0;
    while (i < active.items.len) {
        if (active.items[i].end < current_start) {
            _ = active.orderedRemove(i);
            continue;
        }
        const vreg = active.items[i].vreg;
        if (regs.get(vreg)) |r| {
            for (free_regs.items, 0..) |fr, j| {
                if (fr == r) {
                    _ = free_regs.orderedRemove(j);
                    break;
                }
            }
        }
        i += 1;
    }
}

fn containsReg(list: []const i16, reg: i16) bool {
    for (list) |r| {
        if (r == reg) return true;
    }
    return false;
}

fn findAvailReg(free_regs: *const std.ArrayList(i16), preferred: []const i16) ?i16 {    for (preferred) |r| {
        for (free_regs.items) |fr| {
            if (fr == r) return r;
        }
    }
    return null;
}

fn removeReg(free_regs: *std.ArrayList(i16), reg: i16) void {
    for (free_regs.items, 0..) |r, i| {
        if (r == reg) {
            _ = free_regs.orderedRemove(i);
            return;
        }
    }
}

fn insertSortedByEnd(list: *std.ArrayList(LiveInterval), item: LiveInterval) !void {
    var i: usize = 0;
    while (i < list.items.len and list.items[i].end < item.end) {
        i += 1;
    }
    try list.insert(i, item);
}
