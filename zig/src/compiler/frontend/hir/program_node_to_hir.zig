const std = @import("std");
const Allocator = std.mem.Allocator;
const ast = @import("../ast.zig");
const hir_arena = @import("arena.zig");
const item_mod = @import("item.zig");
const body_mod = @import("body.zig");
const expr_mod = @import("expr.zig");
const stmt_mod = @import("stmt.zig");
const pattern_mod = @import("pattern.zig");
const literal_mod = @import("literal.zig");
const ids_mod = @import("../foundation/ids/ids.zig");

const HirArena = hir_arena.HirArena;
const HirItem = item_mod.HirItem;
const HirItemKind = item_mod.HirItem.HirItemKind;
const HirBody = body_mod.HirBody;
const HirExpr = expr_mod.HirExpr;
const HirExprKind = expr_mod.HirExpr.HirExprKind;
const HirStmt = stmt_mod.HirStmt;
const HirStmtKind = stmt_mod.HirStmt.HirStmtKind;
const HirPattern = pattern_mod.HirPattern;
const HirPatternKind = pattern_mod.HirPattern.HirPatternKind;
const HirLiteral = literal_mod.HirLiteral;
const HirTy = hir_arena.HirTy;
const BinOp = expr_mod.BinOp;
const UnaryOp = expr_mod.UnaryOp;
const LocalKind = stmt_mod.LocalKind;
const Visibility = item_mod.HirItem.HirItemKind.Visibility;

const ExprId = ids_mod.ExprId;
const StmtId = ids_mod.StmtId;
const ItemId = ids_mod.ItemId;
const BodyId = ids_mod.BodyId;
const PatId = ids_mod.PatId;
const DefId = ids_mod.DefId;
const SymbolId = ids_mod.SymbolId;
const TypeId = ids_mod.TypeId;
const OwnerId = ids_mod.OwnerId;
const LabelId = ids_mod.LabelId;

pub const ConvertError = error{
    OutOfMemory,
    InvalidSyntax,
    UnsupportedConstruct,
};

pub const ProgramNodeToHir = struct {
    allocator: Allocator,
    program: *const ast.ProgramNode,
    hir: *HirArena,
    sema: *const SemaView,

    name_to_def: std.StringHashMap(DefId),
    struct_of_def: std.AutoHashMap(DefId, []const u8),
    next_def: u32,
    next_sym: u32,
    match_seq: u32,

    pub const SemaView = struct {
        func_names: []const []const u8,
        struct_names: []const []const u8,
        enum_names: []const []const u8,

        pub fn fromSemaResult(sema: *const @import("../sema/sema.zig").SemaResult) SemaView {
            return .{
                .func_names = sema.defined_func_names.items,
                .struct_names = sema.defined_struct_names.items,
                .enum_names = sema.defined_enum_names.items,
            };
        }

        pub fn isFunction(self: *const SemaView, name: []const u8) bool {
            for (self.func_names) |n| {
                if (std.mem.eql(u8, n, name)) return true;
            }
            return false;
        }

        pub fn isStruct(self: *const SemaView, name: []const u8) bool {
            for (self.struct_names) |n| {
                if (std.mem.eql(u8, n, name)) return true;
            }
            return false;
        }

        pub fn isEnum(self: *const SemaView, name: []const u8) bool {
            for (self.enum_names) |n| {
                if (std.mem.eql(u8, n, name)) return true;
            }
            return false;
        }
    };

    pub fn init(allocator: Allocator, program: *const ast.ProgramNode, hir: *HirArena, sema: *const SemaView) ProgramNodeToHir {
        return .{
            .allocator = allocator,
            .program = program,
            .hir = hir,
            .sema = sema,
            .name_to_def = std.StringHashMap(DefId).init(allocator),
            .struct_of_def = std.AutoHashMap(DefId, []const u8).init(allocator),
            .next_def = 1,
            .next_sym = 1,
            .match_seq = 0,
        };
    }

    pub fn deinit(self: *ProgramNodeToHir) void {
        self.name_to_def.deinit();
        self.struct_of_def.deinit();
    }

    pub fn convert(self: *ProgramNodeToHir) ConvertError!void {
        const p = self.program;
        try self.registerBuiltins();
        for (p.metal.func_defs.items) |*f| try self.lowerFunction(f);
        for (p.metal.entries.items) |*e| try self.lowerEntry(e);
        for (p.plan.states.items) |*s| try self.lowerState(s);
        for (p.metal.kernels.items) |*k| try self.lowerKernel(k);
    }

    fn registerBuiltins(self: *ProgramNodeToHir) ConvertError!void {
        const builtins = [_]struct { name: []const u8, ret_ty: []const u8 }{
            .{ .name = "print", .ret_ty = "void" },
            .{ .name = "print_i64", .ret_ty = "void" },
            .{ .name = "print_u64", .ret_ty = "void" },
            .{ .name = "print_f64", .ret_ty = "void" },
            .{ .name = "print_bool", .ret_ty = "void" },
            .{ .name = "print_str", .ret_ty = "void" },
            .{ .name = "read_i64", .ret_ty = "i64" },
            .{ .name = "malloc", .ret_ty = "u64" },
            .{ .name = "free", .ret_ty = "void" },
            .{ .name = "ptr_load", .ret_ty = "i64" },
            .{ .name = "ptr_store", .ret_ty = "void" },
        };
        for (builtins) |b| {
            const def_id = try self.getOrCreateDef(b.name);
            const ret_ty = self.typeNameToId(b.ret_ty);
            _ = self.hir.addItem(.{
                .span = .{ .file_id = 0, .start = 0, .end = 0 },
                .kind = .{ .extern_fn = .{
                    .name = SymbolId.INVALID,
                    .name_bytes = try self.hir.allocator().dupe(u8, b.name),
                    .def_id = def_id,
                    .params = &.{},
                    .return_type = ret_ty,
                    .visibility = .public,
                } },
            });
        }
    }

    fn allocDef(self: *ProgramNodeToHir) DefId {
        const id = self.next_def;
        self.next_def += 1;
        return DefId.new(id);
    }

    fn allocSym(self: *ProgramNodeToHir) SymbolId {
        const id = self.next_sym;
        self.next_sym += 1;
        return SymbolId.new(id);
    }

    fn getOrCreateDef(self: *ProgramNodeToHir, name: []const u8) !DefId {
        if (self.name_to_def.get(name)) |d| return d;
        const d = self.allocDef();
        try self.name_to_def.put(name, d);
        return d;
    }

    fn lowerFunction(self: *ProgramNodeToHir, func: *const ast.EntryDecl) ConvertError!void {
        const def_id = try self.getOrCreateDef(func.name);
        const sym_id = self.allocSym();
        const ret_ty = self.typeNameToId(func.return_type);

        var params = std.ArrayList(HirItemKind.Param).init(self.hir.allocator());
        for (func.params.items) |*p| {
            const p_def = self.allocDef();
            const p_sym = self.allocSym();
            try params.append(.{
                .name = p_sym,
                .def_id = p_def,
                .ty = self.typeNameToId(p.type_name),
                .span = .{ .file_id = 0, .start = 0, .end = 0 },
            });
        }

        var bb = BodyBuilder{
            .allocator = self.allocator,
            .hir = self.hir,
            .bridge = self,
            .def_scope = std.StringHashMap(DefId).init(self.allocator),
            .func_return_types = std.StringHashMap(TypeId).init(self.allocator),
            .in_loop = false,
            .stmt_depth = 0,
            .local_count = 0,
        };
        defer bb.def_scope.deinit();
        defer bb.func_return_types.deinit();

        for (params.items, 0..) |hp, i| {
            try bb.def_scope.put(func.params.items[i].name, hp.def_id);
        }

        const body_lines = func.body_lines.items;
        const body_expr = try self.lowerBodyStr(&bb, body_lines);

        const body = HirBody{ .owner = OwnerId.new(def_id.index), .entry = body_expr, .local_count = @intCast(bb.local_count) };
        const body_id_final = self.hir.addBody(body);

        const item = HirItem{
            .span = .{ .file_id = 0, .start = 0, .end = 0 },
            .kind = .{ .fn_decl = .{
                .name = sym_id,
                .name_bytes = func.name,
                .def_id = def_id,
                .params = params.toOwnedSlice() catch return error.OutOfMemory,
                .return_type = ret_ty,
                .body = body_id_final,
                .visibility = .public,
            } },
        };
        _ = self.hir.addItem(item);
    }

    fn lowerEntry(self: *ProgramNodeToHir, entry: *const ast.EntryDecl) ConvertError!void {
        try self.lowerFunction(entry);
    }

    fn lowerRawBody(self: *ProgramNodeToHir, def_id: DefId, body_str: []const u8, vars: []const StateVarBinding) ConvertError!?BodyId {
        if (std.mem.trim(u8, body_str, " \t\r\n").len == 0) return null;
        var bb = BodyBuilder{
            .allocator = self.allocator,
            .hir = self.hir,
            .bridge = self,
            .def_scope = std.StringHashMap(DefId).init(self.allocator),
            .func_return_types = std.StringHashMap(TypeId).init(self.allocator),
            .in_loop = false,
            .stmt_depth = 0,
            .local_count = 0,
        };
        defer bb.def_scope.deinit();
        defer bb.func_return_types.deinit();
        for (vars) |v| {
            bb.def_scope.put(v.name, v.def_id) catch return error.OutOfMemory;
        }
        const lines = [_][]const u8{body_str};
        const expr = try self.lowerBodyStr(&bb, &lines);
        const body = HirBody{ .owner = OwnerId.new(def_id.index), .entry = expr, .local_count = @intCast(bb.local_count) };
        return self.hir.addBody(body);
    }

    fn lowerState(self: *ProgramNodeToHir, state: *const ast.StateDefNode) ConvertError!void {
        const def_id = try self.getOrCreateDef(state.name);
        const sym_id = self.allocSym();

        var var_bindings = std.ArrayList(StateVarBinding).init(self.allocator);
        defer var_bindings.deinit();

        var fields = std.ArrayList(HirItemKind.StateVar).init(self.hir.allocator());
        for (state.variables.items) |*v| {
            const v_def = self.allocDef();
            const v_ty = self.typeNameToId(v.type_name orelse "i64");
            try fields.append(.{
                .name = self.allocSym(),
                .def_id = v_def,
                .ty = v_ty,
                .default = null,
            });
            try var_bindings.append(.{ .name = v.name, .def_id = v_def, .ty = v_ty });
        }

        var transitions = std.ArrayList(HirItemKind.Transition).init(self.hir.allocator());
        for (state.transitions.items) |*t| {
            const t_def = try self.getOrCreateDef(t.target);

            var guard_expr: ?ExprId = null;
            var guard_body: ?BodyId = null;
            if (t.guard) |guard_text| {
                if (std.mem.trim(u8, guard_text, " \t\r\n").len > 0) {
                    var gb = BodyBuilder{
                        .allocator = self.allocator,
                        .hir = self.hir,
                        .bridge = self,
                        .def_scope = std.StringHashMap(DefId).init(self.allocator),
                        .func_return_types = std.StringHashMap(TypeId).init(self.allocator),
                        .in_loop = false,
                        .stmt_depth = 0,
                        .local_count = 0,
                    };
                    defer gb.def_scope.deinit();
                    defer gb.func_return_types.deinit();
                    for (var_bindings.items) |vb| {
                        gb.def_scope.put(vb.name, vb.def_id) catch return error.OutOfMemory;
                    }
                    guard_expr = try self.lowerExprStr(&gb, guard_text);

                    const ret_text = try std.fmt.allocPrint(self.allocator, "return {s}", .{guard_text});
                    defer self.allocator.free(ret_text);
                    guard_body = try self.lowerRawBody(def_id, ret_text, var_bindings.items);
                }
            }

            var transition_body: ?BodyId = null;
            if (t.body) |body_str| {
                transition_body = try self.lowerRawBody(def_id, body_str, var_bindings.items);
            }

            try transitions.append(.{
                .event = if (t.event_name) |_| blk: {
                    const e_sym = self.allocSym();
                    break :blk e_sym;
                } else null,
                .target = t_def,
                .guard = guard_expr,
                .guard_body = guard_body,
                .body = transition_body,
                .priority = if (t.hot_weight) |hw| @intFromFloat(hw) else 0,
                .attrs = &.{},
            });
        }

        const entry_body = if (state.enter_body) |body_str| try self.lowerRawBody(def_id, body_str, var_bindings.items) else null;
        const exit_body = if (state.exit_body) |body_str| try self.lowerRawBody(def_id, body_str, var_bindings.items) else null;

        const item = HirItem{
            .span = .{ .file_id = 0, .start = 0, .end = 0 },
            .kind = .{ .state_item = .{
                .name = sym_id,
                .def_id = def_id,
                .attrs = &.{},
                .fields = fields.toOwnedSlice() catch return error.OutOfMemory,
                .entry = entry_body,
                .exit = exit_body,
                .transitions = transitions.toOwnedSlice() catch return error.OutOfMemory,
                .parent = null,
                .visibility = .public,
            } },
        };
        _ = self.hir.addItem(item);
    }

    fn lowerKernel(self: *ProgramNodeToHir, kernel: *const ast.KernelDecl) ConvertError!void {
        const def_id = try self.getOrCreateDef(kernel.name);
        const sym_id = self.allocSym();

        const item = HirItem{
            .span = .{ .file_id = 0, .start = 0, .end = 0 },
            .kind = .{ .kernel_item = .{
                .name = sym_id,
                .def_id = def_id,
                .attrs = &.{},
                .entries = &.{},
                .bindings = &.{},
                .dispatch = .{ .x = 1, .y = 1, .z = 1 },
                .visibility = .public,
            } },
        };
        _ = self.hir.addItem(item);
    }

    fn typeNameToId(self: *ProgramNodeToHir, type_name: ?[]const u8) TypeId {
        const raw = type_name orelse return TypeId.INVALID;
        const name = std.mem.trim(u8, raw, " \t\r\n");
        if (name.len > 0 and name[0] == '[') {
            const close = std.mem.indexOfScalar(u8, name, ']') orelse return TypeId.INVALID;
            const len_text = std.mem.trim(u8, name[1..close], " \t\r\n");
            if (len_text.len == 0) return TypeId.INVALID;
            const length = std.fmt.parseInt(u64, len_text, 10) catch return TypeId.INVALID;
            const elem = self.typeNameToId(std.mem.trim(u8, name[close + 1 ..], " \t\r\n"));
            if (!elem.isValid()) return TypeId.INVALID;
            return self.hir.addType(.{ .array = .{ .element = elem, .length = length } });
        }
        const builtin_kind: ?HirTy.BuiltinKind = if (std.mem.eql(u8, name, "void"))
            .void_type
        else if (std.mem.eql(u8, name, "bool"))
            .bool
        else if (std.mem.eql(u8, name, "i8"))
            .i8
        else if (std.mem.eql(u8, name, "i16"))
            .i16
        else if (std.mem.eql(u8, name, "i32"))
            .i32
        else if (std.mem.eql(u8, name, "i64") or std.mem.eql(u8, name, "int"))
            .i64
        else if (std.mem.eql(u8, name, "u8"))
            .u8
        else if (std.mem.eql(u8, name, "u16"))
            .u16
        else if (std.mem.eql(u8, name, "u32"))
            .u32
        else if (std.mem.eql(u8, name, "u64"))
            .u64
        else if (std.mem.eql(u8, name, "f32"))
            .f32
        else if (std.mem.eql(u8, name, "f64"))
            .f64
        else if (std.mem.eql(u8, name, "string") or std.mem.eql(u8, name, "str"))
            .str
        else if (std.mem.eql(u8, name, "never"))
            .never
        else if (std.mem.eql(u8, name, "char"))
            .char_type
        else
            null;

        if (builtin_kind) |bk| {
            return self.hir.addType(.{ .builtin = .{ .kind = bk } });
        }

        for (self.program.metal.enums.items) |ed| {
            if (std.mem.eql(u8, ed.name, name)) {
                return self.hir.addType(.{ .builtin = .{ .kind = .i64 } });
            }
        }

        if (self.program.metal.struct_defs.get(name)) |sd| {
            const elem = self.hir.addType(.{ .builtin = .{ .kind = .i64 } });
            const length: u64 = if (sd.fields.items.len == 0) 1 else sd.fields.items.len;
            return self.hir.addType(.{ .array = .{ .element = elem, .length = length } });
        }

        if (self.sema.isStruct(name) or self.sema.isEnum(name)) {
            const sym = self.allocSym();
            return self.hir.addType(.{ .named = .{ .name = sym, .args = &.{} } });
        }

        return TypeId.INVALID;
    }

    fn lowerBodyStr(self: *ProgramNodeToHir, bb: *BodyBuilder, lines: []const []const u8) ConvertError!ExprId {
        var joined = std.ArrayList(u8).init(self.hir.allocator());
        defer joined.deinit();
        for (lines) |line| {
            const trimmed = std.mem.trim(u8, line, " \t\r\n");
            if (trimmed.len == 0) continue;
            if (joined.items.len > 0) joined.append(';') catch return error.OutOfMemory;
            joined.appendSlice(trimmed) catch return error.OutOfMemory;
        }

        var stmts = std.ArrayList(StmtId).init(self.hir.allocator());
        try self.parseBodyStr(bb, joined.items, &stmts);

        return self.hir.addExpr(.{
            .span = .{ .file_id = 0, .start = 0, .end = 0 },
            .ty = TypeId.INVALID,
            .kind = .{ .block = .{
                .stmts = stmts.toOwnedSlice() catch return error.OutOfMemory,
                .result = self.makeMissingExpr(),
            } },
        });
    }

    /// Desugar `var p = Point { x: 1, y: 2 }` into per-field assignments.
    /// Structs are laid out as arrays of i64 slots, so this reuses the normal
    /// field write path. Missing fields are zero-filled.
    fn lowerStructLiteral(self: *ProgramNodeToHir, bb: *BodyBuilder, var_name: []const u8, lit: StructLiteralParts, stmts: *std.ArrayList(StmtId)) ConvertError!void {
        const sd = self.program.metal.struct_defs.get(lit.name) orelse return;
        const parts = try splitTopLevel(self.hir.allocator(), lit.body, ',');
        for (sd.fields.items) |f| {
            var value_text: []const u8 = "0";
            for (parts) |part| {
                const colon = std.mem.indexOfScalar(u8, part, ':') orelse continue;
                const field_name = std.mem.trim(u8, part[0..colon], " \t\r\n");
                if (std.mem.eql(u8, field_name, f.name)) {
                    value_text = std.mem.trim(u8, part[colon + 1 ..], " \t\r\n");
                    break;
                }
            }
            const field_line = try std.fmt.allocPrint(self.hir.allocator(), "{s}.{s} = {s}", .{ var_name, f.name, value_text });
            try self.lowerStmtLine(bb, field_line, stmts);
        }
    }

    /// Zero-fills array elements `[from, length)` using a compile-time-sized
    /// loop with a hidden induction variable.
    fn emitArrayZeroFill(
        self: *ProgramNodeToHir,
        bb: *BodyBuilder,
        name: []const u8,
        from: u64,
        length: u64,
        def_index: u32,
        stmts: *std.ArrayList(StmtId),
    ) ConvertError!void {
        const idx_name = try std.fmt.allocPrint(self.hir.allocator(), "__bpc_fill_{d}", .{def_index});
        const decl = try std.fmt.allocPrint(self.hir.allocator(), "var {s}: i64 = {d}", .{ idx_name, from });
        try self.lowerStmtLine(bb, decl, stmts);
        const loop = try std.fmt.allocPrint(
            self.hir.allocator(),
            "while {s} < {d} {{ {s}[{s}] = 0; {s} += 1; }}",
            .{ idx_name, length, name, idx_name, idx_name },
        );
        try self.lowerStmtLine(bb, loop, stmts);
    }

    fn lowerStmtLine(self: *ProgramNodeToHir, bb: *BodyBuilder, line: []const u8, stmts: *std.ArrayList(StmtId)) ConvertError!void {
        const t = std.mem.trim(u8, try stripLineComments(self.hir.allocator(), line), " \t\r\n");
        if (t.len == 0) return;

        if (std.mem.startsWith(u8, t, "match ") or std.mem.startsWith(u8, t, "match(")) {
            try self.lowerMatchStmt(bb, t, stmts);
            return;
        }

        if (std.mem.startsWith(u8, t, "return")) {
            const rest = std.mem.trim(u8, t["return".len..], " \t\r\n");
            const val = if (rest.len > 0) try self.lowerExprStr(bb, rest) else self.makeMissingExpr();
            try stmts.append(self.hir.addStmt(.{
                .span = .{ .file_id = 0, .start = 0, .end = 0 },
                .kind = .{ .return_stmt = .{ .value = val } },
            }));
            return;
        }

        if (std.mem.startsWith(u8, t, "var ") or std.mem.startsWith(u8, t, "let ")) {
            const is_let = std.mem.startsWith(u8, t, "let ");
            const prefix: usize = 4;
            var rest = std.mem.trim(u8, t[prefix..], " \t\r\n");
            if (std.mem.startsWith(u8, rest, "mut ")) rest = std.mem.trim(u8, rest["mut ".len..], " \t\r\n");
            const name = extractName(rest);
            if (name.len == 0) return;

            const p_def = self.allocDef();
            try bb.def_scope.put(name, p_def);

            var var_ty: ?TypeId = null;
            var type_text: ?[]const u8 = null;
            if (extractVarType(rest)) |vt| {
                var_ty = self.typeNameToId(vt);
                type_text = vt;
            }
            if (type_text) |vt| {
                if (self.program.metal.struct_defs.get(vt) != null) {
                    try self.struct_of_def.put(p_def, vt);
                }
            }

            var init_expr: ?ExprId = null;
            var init_text: []const u8 = "";
            var array_literal: ?[]const u8 = null;
            var struct_literal: ?StructLiteralParts = null;
            const has_array_annotation = self.arrayLength(var_ty) != null;
            if (findAssignOp(rest)) |eq| {
                const expr_str = std.mem.trim(u8, rest[eq + 1 ..], " \t\r\n");
                init_text = expr_str;
                if (parseStructLiteral(expr_str)) |sl| {
                    if (self.program.metal.struct_defs.get(sl.name) != null) {
                        struct_literal = sl;
                        var_ty = self.typeNameToId(sl.name);
                    } else {
                        init_expr = try self.lowerExprStr(bb, expr_str);
                    }
                } else if (has_array_annotation and expr_str.len > 1 and
                    expr_str[0] == '[' and expr_str[expr_str.len - 1] == ']')
                {
                    array_literal = expr_str;
                } else {
                    init_expr = try self.lowerExprStr(bb, expr_str);
                }
            }
            if (var_ty == null) var_ty = self.inferTypeFromText(init_text);
            if (!has_array_annotation and var_ty != null and init_text.len > 1 and
                init_text[0] == '[' and init_text[init_text.len - 1] == ']')
            {
                const items = try splitTopLevel(self.hir.allocator(), init_text[1 .. init_text.len - 1], ',');
                const elem_ty = if (items.len > 0) self.inferTypeFromText(items[0]) else self.typeNameToId("i64");
                var_ty = self.hir.addType(.{ .array = .{ .element = elem_ty, .length = items.len } });
                array_literal = init_text;
                init_expr = null;
            }
            if (struct_literal) |sl| {
                if (var_ty == null) var_ty = self.typeNameToId(sl.name);
                try self.struct_of_def.put(p_def, sl.name);
                init_expr = null;
            }

            const pat = self.hir.addPattern(.{
                .span = .{ .file_id = 0, .start = 0, .end = 0 },
                .kind = .{ .binding = .{
                    .def = p_def,
                    .sub_pattern = PatId.INVALID,
                    .ty = var_ty orelse TypeId.INVALID,
                    .mutable = !is_let,
                } },
            });

            bb.local_count += 1;

            try stmts.append(self.hir.addStmt(.{
                .span = .{ .file_id = 0, .start = 0, .end = 0 },
                .kind = .{ .local_decl = .{
                    .kind = if (is_let) .let else .@"var",
                    .pattern = pat,
                    .type_annotation = var_ty,
                    .init = init_expr,
                } },
            }));

            if (struct_literal) |sl| {
                try self.lowerStructLiteral(bb, name, sl, stmts);
            } else if (init_expr == null) {
                if (self.arrayLength(var_ty)) |length| {
                    const items: []const []const u8 = if (array_literal) |lit|
                        try splitTopLevel(self.hir.allocator(), lit[1 .. lit.len - 1], ',')
                    else
                        &[_][]const u8{};
                    // Explicit elements are emitted one by one; the remainder
                    // is zero-filled with a loop instead of one store per
                    // element. Large arrays (e.g. [50000]i64) used to explode
                    // into hundreds of thousands of BIR instructions, which
                    // made optimisation passes take minutes.
                    var i: u64 = 0;
                    while (i < items.len and i < length) : (i += 1) {
                        const elem_line = try std.fmt.allocPrint(self.hir.allocator(), "{s}[{d}] = {s}", .{ name, i, items[i] });
                        try self.lowerStmtLine(bb, elem_line, stmts);
                    }
                    if (i < length) {
                        try self.emitArrayZeroFill(bb, name, i, length, p_def.index, stmts);
                    }
                }
            }
            return;
        }

        if (std.mem.startsWith(u8, t, "if ") or std.mem.startsWith(u8, t, "if(")) {
            try self.lowerIfStmt(bb, t, stmts);
            return;
        }

        if (std.mem.startsWith(u8, t, "while ") or std.mem.startsWith(u8, t, "while(")) {
            try self.lowerWhileStmt(bb, t, stmts);
            return;
        }

        if (std.mem.startsWith(u8, t, "for ") or std.mem.startsWith(u8, t, "for(")) {
            try self.lowerForStmt(bb, t, stmts);
            return;
        }

        if (std.mem.eql(u8, t, "break")) {
            try stmts.append(self.hir.addStmt(.{
                .span = .{ .file_id = 0, .start = 0, .end = 0 },
                .kind = .{ .break_stmt = .{ .label = null, .value = null } },
            }));
            return;
        }

        if (std.mem.eql(u8, t, "continue")) {
            try stmts.append(self.hir.addStmt(.{
                .span = .{ .file_id = 0, .start = 0, .end = 0 },
                .kind = .{ .continue_stmt = .{ .label = null } },
            }));
            return;
        }

        if (findCompoundOp(t)) |cp| {
            const lhs = std.mem.trim(u8, t[0..cp.idx], " \t\r\n");
            const rhs = std.mem.trim(u8, t[cp.idx + 2 ..], " \t\r\n");
            if (lhs.len > 0 and rhs.len > 0 and isSimpleName(lhs) and bb.def_scope.get(lhs) != null) {
                const target = try self.lowerExprStr(bb, lhs);
                const left = try self.lowerExprStr(bb, lhs);
                const right = try self.lowerExprStr(bb, rhs);
                const bin = self.hir.addExpr(.{
                    .span = .{ .file_id = 0, .start = 0, .end = 0 },
                    .ty = TypeId.INVALID,
                    .kind = .{ .binary = .{ .op = cp.op, .left = left, .right = right } },
                });
                const assign_expr = self.hir.addExpr(.{
                    .span = .{ .file_id = 0, .start = 0, .end = 0 },
                    .ty = TypeId.INVALID,
                    .kind = .{ .assign = .{ .target = target, .value = bin } },
                });
                try stmts.append(self.hir.addStmt(.{
                    .span = .{ .file_id = 0, .start = 0, .end = 0 },
                    .kind = .{ .expr = .{ .expr = assign_expr } },
                }));
                return;
            }
        }

        if (findAssignOp(t)) |eq_idx| {
            const lhs = std.mem.trim(u8, t[0..eq_idx], " \t\r\n");
            const rhs = std.mem.trim(u8, t[eq_idx + 1 ..], " \t\r\n");
            if (lhs.len > 0 and rhs.len > 0) {
                const declared = bb.def_scope.get(lhs) != null;
                if (!declared and isSimpleName(lhs)) {
                    const p_def = self.allocDef();
                    try bb.def_scope.put(lhs, p_def);
                    const var_ty = self.inferTypeFromText(rhs);
                    const init_expr = try self.lowerExprStr(bb, rhs);
                    const pat = self.hir.addPattern(.{
                        .span = .{ .file_id = 0, .start = 0, .end = 0 },
                        .kind = .{ .binding = .{
                            .def = p_def,
                            .sub_pattern = PatId.INVALID,
                            .ty = var_ty,
                            .mutable = true,
                        } },
                    });
                    bb.local_count += 1;
                    try stmts.append(self.hir.addStmt(.{
                        .span = .{ .file_id = 0, .start = 0, .end = 0 },
                        .kind = .{ .local_decl = .{
                            .kind = .@"var",
                            .pattern = pat,
                            .type_annotation = var_ty,
                            .init = init_expr,
                        } },
                    }));
                    return;
                }

                const target = try self.lowerExprStr(bb, lhs);
                const val = try self.lowerExprStr(bb, rhs);
                const assign_expr = self.hir.addExpr(.{
                    .span = .{ .file_id = 0, .start = 0, .end = 0 },
                    .ty = TypeId.INVALID,
                    .kind = .{ .assign = .{ .target = target, .value = val } },
                });
                try stmts.append(self.hir.addStmt(.{
                    .span = .{ .file_id = 0, .start = 0, .end = 0 },
                    .kind = .{ .expr = .{ .expr = assign_expr } },
                }));
                return;
            }
        }

        const expr = try self.lowerExprStr(bb, t);
        try stmts.append(self.hir.addStmt(.{
            .span = .{ .file_id = 0, .start = 0, .end = 0 },
            .kind = .{ .expr = .{ .expr = expr } },
        }));
    }

    fn lowerIfStmt(self: *ProgramNodeToHir, bb: *BodyBuilder, line: []const u8, stmts: *std.ArrayList(StmtId)) ConvertError!void {
        const rest = std.mem.trim(u8, line[2..], " \t\r\n");
        const cb = findBraceBlock(rest) orelse return;
        if (cb.body_end >= rest.len) return;
        const cond_str = std.mem.trim(u8, rest[0 .. cb.body_start - 1], " \t\r\n");
        const body_str = std.mem.trim(u8, rest[cb.body_start..cb.body_end], " \t\r\n");

        const cond = try self.lowerExprStr(bb, cond_str);
        var then_stmts = std.ArrayList(StmtId).init(self.hir.allocator());
        try self.parseBodyStr(bb, body_str, &then_stmts);
        const then_block = self.hir.addStmt(.{
            .span = .{ .file_id = 0, .start = 0, .end = 0 },
            .kind = .{ .block = .{ .stmts = then_stmts.toOwnedSlice() catch return error.OutOfMemory } },
        });

        var else_block: ?StmtId = null;
        const after = std.mem.trim(u8, rest[cb.body_end + 1 ..], " \t\r\n");
        if (std.mem.startsWith(u8, after, "else")) {
            const else_rest = std.mem.trim(u8, after["else".len..], " \t\r\n");
            var else_stmts = std.ArrayList(StmtId).init(self.hir.allocator());
            if (std.mem.startsWith(u8, else_rest, "if ") or std.mem.startsWith(u8, else_rest, "if(")) {
                try self.lowerIfStmt(bb, else_rest, &else_stmts);
            } else if (findBraceBlock(else_rest)) |eb| {
                const else_body = std.mem.trim(u8, else_rest[eb.body_start..eb.body_end], " \t\r\n");
                try self.parseBodyStr(bb, else_body, &else_stmts);
            }
            if (else_stmts.items.len > 0) {
                else_block = self.hir.addStmt(.{
                    .span = .{ .file_id = 0, .start = 0, .end = 0 },
                    .kind = .{ .block = .{ .stmts = else_stmts.toOwnedSlice() catch return error.OutOfMemory } },
                });
            }
        }

        try stmts.append(self.hir.addStmt(.{
            .span = .{ .file_id = 0, .start = 0, .end = 0 },
            .kind = .{ .if_stmt = .{
                .condition = cond,
                .then_branch = then_block,
                .else_branch = else_block,
            } },
        }));
    }

    fn lowerWhileStmt(self: *ProgramNodeToHir, bb: *BodyBuilder, line: []const u8, stmts: *std.ArrayList(StmtId)) ConvertError!void {
        const rest = std.mem.trim(u8, line[5..], " \t\r\n");
        const cb = findBraceBlock(rest) orelse return;
        const cond_str = std.mem.trim(u8, rest[0 .. cb.body_start - 1], " \t\r\n");
        const body_str = std.mem.trim(u8, rest[cb.body_start..cb.body_end], " \t\r\n");

        const cond = try self.lowerExprStr(bb, cond_str);
        var body_stmts = std.ArrayList(StmtId).init(self.hir.allocator());
        try self.parseBodyStr(bb, body_str, &body_stmts);
        const body_block = self.hir.addStmt(.{
            .span = .{ .file_id = 0, .start = 0, .end = 0 },
            .kind = .{ .block = .{ .stmts = body_stmts.toOwnedSlice() catch return error.OutOfMemory } },
        });

        const saved = bb.in_loop;
        bb.in_loop = true;
        try stmts.append(self.hir.addStmt(.{
            .span = .{ .file_id = 0, .start = 0, .end = 0 },
            .kind = .{ .while_stmt = .{
                .condition = cond,
                .body = body_block,
            } },
        }));
        bb.in_loop = saved;
    }

    fn lowerForStmt(self: *ProgramNodeToHir, bb: *BodyBuilder, line: []const u8, stmts: *std.ArrayList(StmtId)) ConvertError!void {
        const rest = std.mem.trim(u8, line[3..], " \t\r\n");
        const cb = findBraceBlock(rest) orelse return;
        const header = std.mem.trim(u8, rest[0 .. cb.body_start - 1], " \t\r\n");
        const body_str = std.mem.trim(u8, rest[cb.body_start..cb.body_end], " \t\r\n");

        if (std.mem.indexOf(u8, header, " in ")) |in_pos| {
            const name = std.mem.trim(u8, header[0..in_pos], " \t\r\n");
            const range = std.mem.trim(u8, header[in_pos + 4 ..], " \t\r\n");
            if (std.mem.indexOf(u8, range, "..")) |dots| {
                const start = std.mem.trim(u8, range[0..dots], " \t\r\n");
                const end = std.mem.trim(u8, range[dots + 2 ..], " \t\r\n");
                if (isSimpleName(name) and start.len > 0 and end.len > 0) {
                    const decl = try std.fmt.allocPrint(self.allocator, "var {s} = {s}", .{ name, start });
                    defer self.allocator.free(decl);
                    try self.lowerStmtLine(bb, decl, stmts);

                    var body_stmts = std.ArrayList(StmtId).init(self.hir.allocator());
                    try self.parseBodyStr(bb, body_str, &body_stmts);

                    const update = try std.fmt.allocPrint(self.allocator, "{s} = {s} + 1", .{ name, name });
                    defer self.allocator.free(update);
                    try self.lowerStmtLine(bb, update, &body_stmts);

                    const cond_text = try std.fmt.allocPrint(self.allocator, "{s} < {s}", .{ name, end });
                    defer self.allocator.free(cond_text);
                    const cond = try self.lowerExprStr(bb, cond_text);

                    const body_block = self.hir.addStmt(.{
                        .span = .{ .file_id = 0, .start = 0, .end = 0 },
                        .kind = .{ .block = .{ .stmts = body_stmts.toOwnedSlice() catch return error.OutOfMemory } },
                    });

                    const saved = bb.in_loop;
                    bb.in_loop = true;
                    try stmts.append(self.hir.addStmt(.{
                        .span = .{ .file_id = 0, .start = 0, .end = 0 },
                        .kind = .{ .while_stmt = .{
                            .condition = cond,
                            .body = body_block,
                        } },
                    }));
                    bb.in_loop = saved;
                    return;
                }
            }
        }

        var parts = std.mem.splitScalar(u8, header, ';');
        const init_str = std.mem.trim(u8, parts.next() orelse "", " \t\r\n");
        const cond_str = std.mem.trim(u8, parts.next() orelse "", " \t\r\n");
        const update_str = std.mem.trim(u8, parts.next() orelse "", " \t\r\n");

        if (init_str.len > 0) try self.lowerStmtLine(bb, init_str, stmts);

        var body_stmts = std.ArrayList(StmtId).init(self.hir.allocator());
        try self.parseBodyStr(bb, body_str, &body_stmts);
        if (update_str.len > 0) try self.lowerStmtLine(bb, update_str, &body_stmts);

        const cond = if (cond_str.len > 0) try self.lowerExprStr(bb, cond_str) else self.makeMissingExpr();
        const body_block = self.hir.addStmt(.{
            .span = .{ .file_id = 0, .start = 0, .end = 0 },
            .kind = .{ .block = .{ .stmts = body_stmts.toOwnedSlice() catch return error.OutOfMemory } },
        });

        const saved = bb.in_loop;
        bb.in_loop = true;
        try stmts.append(self.hir.addStmt(.{
            .span = .{ .file_id = 0, .start = 0, .end = 0 },
            .kind = .{ .while_stmt = .{
                .condition = cond,
                .body = body_block,
            } },
        }));
        bb.in_loop = saved;
    }

    fn parseBodyStr(self: *ProgramNodeToHir, bb: *BodyBuilder, body: []const u8, stmts: *std.ArrayList(StmtId)) ConvertError!void {
        var pos: usize = 0;
        while (pos < body.len) {
            while (pos < body.len and (body[pos] == ' ' or body[pos] == '\t' or body[pos] == '\r' or body[pos] == '\n')) : (pos += 1) {}
            if (pos >= body.len) break;
            if (body[pos] == '{' or body[pos] == '}') {
                pos += 1;
                continue;
            }

            var depth: i32 = 0;
            var in_str = false;
            var start = pos;
            while (pos < body.len) {
                const c = body[pos];
                if (c == '"') in_str = !in_str;
                if (in_str) {
                    pos += 1;
                    continue;
                }
                if (c == '(' or c == '{') depth += 1;
                if (c == ')' or c == '}') {
                    depth -= 1;
                    if (depth < 0) {
                        pos += 1;
                        break;
                    }
                }
                if (c == ';' and depth == 0) {
                    var stmt = std.mem.trim(u8, body[start..pos], " \t\r\n");
                    pos += 1;
                    const is_ctrl = stmt.len > 2 and (std.mem.startsWith(u8, stmt, "for ") or
                        std.mem.startsWith(u8, stmt, "for(") or
                        std.mem.startsWith(u8, stmt, "while ") or
                        std.mem.startsWith(u8, stmt, "while(") or
                        std.mem.startsWith(u8, stmt, "if ") or
                        std.mem.startsWith(u8, stmt, "if("));
                    if (is_ctrl) {
                        var brace_depth: i32 = 0;
                        for (stmt) |ch| {
                            if (ch == '{') brace_depth += 1;
                            if (ch == '}') brace_depth -= 1;
                        }
                        var found_open = std.mem.indexOfScalar(u8, stmt, '{') != null;
                        while (pos < body.len) {
                            if (found_open and brace_depth <= 0) break;
                            while (pos < body.len and (body[pos] == ' ' or body[pos] == '\t' or body[pos] == '\r' or body[pos] == '\n')) : (pos += 1) {}
                            if (pos >= body.len) break;
                            const part_start = pos;
                            while (pos < body.len) {
                                const c2 = body[pos];
                                if (c2 == '"') in_str = !in_str;
                                if (in_str) {
                                    pos += 1;
                                    continue;
                                }
                                if (c2 == '(' or c2 == '{') {
                                    depth += 1;
                                    brace_depth += 1;
                                }
                                if (c2 == ')' or c2 == '}') {
                                    depth -= 1;
                                    brace_depth -= 1;
                                }
                                if (c2 == ';' and depth == 0) break;
                                pos += 1;
                            }
                            const part = std.mem.trim(u8, body[part_start..pos], " \t\r\n");
                            if (part.len > 0) {
                                const merged = std.mem.concat(self.hir.allocator(), u8, &.{ stmt, ";", part }) catch return error.OutOfMemory;
                                stmt = merged;
                            }
                            if (!found_open) found_open = std.mem.indexOfScalar(u8, stmt, '{') != null;
                            if (found_open and brace_depth <= 0) break;
                            if (pos < body.len and body[pos] == ';') pos += 1;
                        }
                    }
                    if (stmt.len > 0) try self.lowerStmtLine(bb, stmt, stmts);
                    start = pos;
                    break;
                }
                pos += 1;
            }
            if (pos >= body.len) {
                if (start < body.len) {
                    const stmt = std.mem.trim(u8, body[start..body.len], " \t\r\n");
                    if (stmt.len > 0) try self.lowerStmtLine(bb, stmt, stmts);
                }
                break;
            }
        }
    }

    fn arrayLength(self: *ProgramNodeToHir, ty: ?TypeId) ?u64 {
        const t = ty orelse return null;
        if (!t.isValid()) return null;
        const ht = self.hir.getType(t) orelse return null;
        return switch (ht) {
            .array => |a| a.length,
            else => null,
        };
    }

    fn inferTypeFromText(self: *ProgramNodeToHir, text: []const u8) TypeId {
        const t = std.mem.trim(u8, text, " \t\r\n");
        if (t.len == 0) return self.typeNameToId("i64");
        if (t[0] == '"') return self.typeNameToId("string");
        if (std.mem.eql(u8, t, "true") or std.mem.eql(u8, t, "false")) return self.typeNameToId("bool");
        if (std.mem.indexOfScalar(u8, t, '.') != null and std.ascii.isDigit(t[0])) return self.typeNameToId("f64");
        return self.typeNameToId("i64");
    }

    fn lowerExprStr(self: *ProgramNodeToHir, bb: *BodyBuilder, expr: []const u8) ConvertError!ExprId {
        const t = std.mem.trim(u8, expr, " \t\r\n");
        if (t.len == 0) return self.makeMissingExpr();

        if (std.mem.eql(u8, t, "true")) {
            return self.hir.addExpr(.{
                .span = .{ .file_id = 0, .start = 0, .end = 0 },
                .ty = TypeId.INVALID,
                .kind = .{ .literal = .{ .value = .{ .boolean = true } } },
            });
        }
        if (std.mem.eql(u8, t, "false")) {
            return self.hir.addExpr(.{
                .span = .{ .file_id = 0, .start = 0, .end = 0 },
                .ty = TypeId.INVALID,
                .kind = .{ .literal = .{ .value = .{ .boolean = false } } },
            });
        }

        if (t.len > 0 and t[0] == '"') {
            if (findStringEnd(t)) |end| {
                if (end == t.len - 1) {
                    const content = try unescapeString(self.hir.allocator(), t[1..end]);
                    return self.hir.addExpr(.{
                        .span = .{ .file_id = 0, .start = 0, .end = 0 },
                        .ty = TypeId.INVALID,
                        .kind = .{ .literal = .{ .value = .{ .string = content } } },
                    });
                }
            }
        }

        if (parseNumericLiteral(t)) |val| {
            return self.hir.addExpr(.{
                .span = .{ .file_id = 0, .start = 0, .end = 0 },
                .ty = TypeId.INVALID,
                .kind = .{ .literal = .{ .value = val } },
            });
        }

        if (t[0] == '(') {
            if (findParenEnd(t, 0)) |end| {
                if (end == t.len - 1) return self.lowerExprStr(bb, t[1..end]);
            }
        }

        const ops = [_]struct { []const u8, BinOp }{
            .{ "||", .or_ }, .{ "&&", .and_ },
            .{ "==", .eq },  .{ "!=", .ne },
            .{ "<=", .le },  .{ ">=", .ge },
            .{ "<", .lt },   .{ ">", .gt },
            .{ "+", .add },  .{ "-", .sub },
            .{ "*", .mul },  .{ "/", .div },
            .{ "%", .mod },
        };
        for (ops) |pair| {
            if (findBinOp(t, pair[0])) |parts| {
                const left = try self.lowerExprStr(bb, parts.left);
                const right = try self.lowerExprStr(bb, parts.right);
                return self.hir.addExpr(.{
                    .span = .{ .file_id = 0, .start = 0, .end = 0 },
                    .ty = TypeId.INVALID,
                    .kind = .{ .binary = .{ .op = pair[1], .left = left, .right = right } },
                });
            }
        }

        // Indexing is checked after binary operators so that `a * b + xs[i]`
        // is parsed as `(a * b) + xs[i]` rather than as an index expression
        // on the object `a * b + xs`.
        if (t[t.len - 1] == ']') {
            if (findIndexParts(t)) |parts| {
                if (parts.object.len > 0 and parts.index.len > 0) {
                    const object = try self.lowerExprStr(bb, parts.object);
                    const index = try self.lowerExprStr(bb, parts.index);
                    return self.hir.addExpr(.{
                        .span = .{ .file_id = 0, .start = 0, .end = 0 },
                        .ty = TypeId.INVALID,
                        .kind = .{ .index = .{ .object = object, .index = index } },
                    });
                }
            }
        }

        if (t[0] == '-' and t.len > 1) {
            const inner = try self.lowerExprStr(bb, t[1..]);
            return self.hir.addExpr(.{
                .span = .{ .file_id = 0, .start = 0, .end = 0 },
                .ty = TypeId.INVALID,
                .kind = .{ .unary = .{ .op = .negate, .operand = inner } },
            });
        }

        if (std.mem.indexOfScalar(u8, t, '(')) |pp| {
            if (pp > 0) {
                const nm = std.mem.trim(u8, t[0..pp], " \t\r\n");
                if (findParenEnd(t, pp)) |c| {
                    if (c == t.len - 1 and isSimpleName(nm)) {
                        return self.lowerCallExpr(bb, nm, std.mem.trim(u8, t[pp + 1 .. c], " \t\r\n"));
                    }
                }
            }
        }

        if (bb.def_scope.get(t)) |d| {
            return self.hir.addExpr(.{
                .span = .{ .file_id = 0, .start = 0, .end = 0 },
                .ty = TypeId.INVALID,
                .kind = .{ .path = .{ .def = d } },
            });
        }

        if (self.fieldAccessIndex(bb, t)) |fa| {
            const object = try self.lowerExprStr(bb, fa.object);
            const index = self.hir.addExpr(.{
                .span = .{ .file_id = 0, .start = 0, .end = 0 },
                .ty = TypeId.INVALID,
                .kind = .{ .literal = .{ .value = .{ .int = fa.index } } },
            });
            return self.hir.addExpr(.{
                .span = .{ .file_id = 0, .start = 0, .end = 0 },
                .ty = TypeId.INVALID,
                .kind = .{ .index = .{ .object = object, .index = index } },
            });
        }

        if (self.enumConstantValue(t)) |value| {
            return self.hir.addExpr(.{
                .span = .{ .file_id = 0, .start = 0, .end = 0 },
                .ty = TypeId.INVALID,
                .kind = .{ .literal = .{ .value = .{ .int = value } } },
            });
        }

        return self.makePath(t);
    }

    fn lowerMatchStmt(self: *ProgramNodeToHir, bb: *BodyBuilder, t: []const u8, stmts: *std.ArrayList(StmtId)) ConvertError!void {
        const Arm = struct { pattern: []const u8, body: []const u8 };

        const rest = std.mem.trim(u8, t["match".len..], " \t\r\n");
        const open = std.mem.indexOfScalar(u8, rest, '{') orelse return;
        const subject = std.mem.trim(u8, rest[0..open], " \t\r\n");
        if (subject.len == 0) return;
        const close = findMatchingBrace(rest, open) orelse return;
        const arms_text = rest[open + 1 .. close];

        var arms = std.ArrayList(Arm).init(self.hir.allocator());
        defer arms.deinit();
        var default_body: ?[]const u8 = null;

        var pos: usize = 0;
        while (pos < arms_text.len) {
            while (pos < arms_text.len) {
                const c = arms_text[pos];
                if (c == ' ' or c == '\t' or c == '\r' or c == '\n' or c == ';' or c == ',') {
                    pos += 1;
                } else break;
            }
            if (pos >= arms_text.len) break;
            const arrow = std.mem.indexOfPos(u8, arms_text, pos, "=>") orelse break;
            const pattern = std.mem.trim(u8, arms_text[pos..arrow], " \t\r\n");
            var p = arrow + 2;
            while (p < arms_text.len and std.ascii.isWhitespace(arms_text[p])) : (p += 1) {}
            var body: []const u8 = "";
            if (p < arms_text.len and arms_text[p] == '{') {
                const bclose = findMatchingBrace(arms_text, p) orelse break;
                body = arms_text[p + 1 .. bclose];
                pos = bclose + 1;
            } else {
                const semi = std.mem.indexOfPos(u8, arms_text, p, ";");
                const end = semi orelse arms_text.len;
                body = std.mem.trim(u8, arms_text[p..end], " \t\r\n");
                pos = if (semi != null) end + 1 else end;
            }
            if (pattern.len == 0) continue;
            if (std.mem.eql(u8, pattern, "_") or std.mem.eql(u8, pattern, "else")) {
                default_body = body;
            } else {
                try arms.append(.{ .pattern = pattern, .body = body });
            }
        }

        const tmp = try std.fmt.allocPrint(self.hir.allocator(), "__match_{d}", .{self.match_seq});
        self.match_seq += 1;

        const decl = try std.fmt.allocPrint(self.hir.allocator(), "var {s} = {s}", .{ tmp, subject });
        try self.lowerStmtLine(bb, decl, stmts);

        if (arms.items.len == 0) {
            if (default_body) |db| {
                if (db.len > 0) try self.parseBodyStr(bb, db, stmts);
            }
            return;
        }

        var cond = std.ArrayList(u8).init(self.hir.allocator());
        defer cond.deinit();
        for (arms.items, 0..) |arm, i| {
            if (i > 0) try cond.appendSlice(" else ");
            try cond.writer().print("if {s} == {s} {{ {s} }}", .{ tmp, arm.pattern, arm.body });
        }
        if (default_body) |db| {
            try cond.writer().print(" else {{ {s} }}", .{db});
        } else {
            try cond.appendSlice(" else { }");
        }
        try self.lowerStmtLine(bb, cond.items, stmts);
    }

    fn fieldAccessIndex(self: *ProgramNodeToHir, bb: *BodyBuilder, text: []const u8) ?struct { object: []const u8, index: i64 } {
        const dot = std.mem.indexOfScalar(u8, text, '.') orelse return null;
        const object = std.mem.trim(u8, text[0..dot], " \t\r\n");
        const field = std.mem.trim(u8, text[dot + 1 ..], " \t\r\n");
        if (!isSimpleName(object) or !isSimpleName(field)) return null;
        const def = bb.def_scope.get(object) orelse return null;
        const struct_name = self.struct_of_def.get(def) orelse return null;
        const sd = self.program.metal.struct_defs.get(struct_name) orelse return null;
        for (sd.fields.items, 0..) |f, i| {
            if (std.mem.eql(u8, f.name, field)) {
                return .{ .object = object, .index = @intCast(i) };
            }
        }
        return null;
    }

    fn enumConstantValue(self: *ProgramNodeToHir, text: []const u8) ?i64 {
        const dot = std.mem.indexOfScalar(u8, text, '.') orelse return null;
        const enum_name = std.mem.trim(u8, text[0..dot], " \t\r\n");
        const member = std.mem.trim(u8, text[dot + 1 ..], " \t\r\n");
        if (!isSimpleName(enum_name) or !isSimpleName(member)) return null;
        for (self.program.metal.enums.items) |ed| {
            if (!std.mem.eql(u8, ed.name, enum_name)) continue;
            for (ed.members.items, 0..) |m, i| {
                if (std.mem.eql(u8, m, member)) return @intCast(i);
            }
            return null;
        }
        return null;
    }

    fn lowerCallExpr(self: *ProgramNodeToHir, bb: *BodyBuilder, name: []const u8, args_str: []const u8) ConvertError!ExprId {
        var args = std.ArrayList(ExprId).init(self.hir.allocator());
        if (args_str.len > 0) {
            var depth: i32 = 0;
            var in_str = false;
            var start: usize = 0;
            for (args_str, 0..) |c, i| {
                if (c == '"') in_str = !in_str;
                if (in_str) continue;
                if (c == '(') depth += 1;
                if (c == ')') depth -= 1;
                if (c == ',' and depth == 0) {
                    const a = std.mem.trim(u8, args_str[start..i], " \t\r\n");
                    if (a.len > 0) {
                        try args.append(try self.lowerExprStr(bb, a));
                    }
                    start = i + 1;
                }
            }
            const last = std.mem.trim(u8, args_str[start..], " \t\r\n");
            if (last.len > 0) {
                try args.append(try self.lowerExprStr(bb, last));
            }
        }

        const callee = try self.makePath(name);
        return self.hir.addExpr(.{
            .span = .{ .file_id = 0, .start = 0, .end = 0 },
            .ty = TypeId.INVALID,
            .kind = .{ .call = .{
                .callee = callee,
                .args = args.toOwnedSlice() catch return error.OutOfMemory,
            } },
        });
    }

    fn makePath(self: *ProgramNodeToHir, name: []const u8) ConvertError!ExprId {
        const d = self.name_to_def.get(name) orelse DefId.INVALID;
        return self.hir.addExpr(.{
            .span = .{ .file_id = 0, .start = 0, .end = 0 },
            .ty = TypeId.INVALID,
            .kind = .{ .path = .{ .def = d } },
        });
    }

    fn makeMissingExpr(self: *ProgramNodeToHir) ExprId {
        return self.hir.addExpr(.{
            .span = .{ .file_id = 0, .start = 0, .end = 0 },
            .ty = TypeId.INVALID,
            .kind = .missing,
        });
    }
};

const StateVarBinding = struct {
    name: []const u8,
    def_id: DefId,
    ty: TypeId,
};

const BodyBuilder = struct {
    allocator: Allocator,
    hir: *HirArena,
    bridge: *ProgramNodeToHir,
    def_scope: std.StringHashMap(DefId),
    func_return_types: std.StringHashMap(TypeId),
    in_loop: bool,
    stmt_depth: u32,
    local_count: u32,
};

fn extractName(rest: []const u8) []const u8 {
    const t = std.mem.trim(u8, rest, " \t\r\n");
    var end: usize = 0;
    while (end < t.len and (std.ascii.isAlphanumeric(t[end]) or t[end] == '_')) : (end += 1) {}
    return t[0..end];
}

fn extractVarType(rest: []const u8) ?[]const u8 {
    const t = std.mem.trim(u8, rest, " \t\r\n");
    // Ignore colons inside struct literals or other nested syntax: a type
    // annotation only appears before the top-level '='.
    var depth: i32 = 0;
    var colon_idx: ?usize = null;
    for (t, 0..) |c, i| {
        if (c == '(' or c == '[' or c == '{') {
            depth += 1;
            continue;
        }
        if (c == ')' or c == ']' or c == '}') {
            if (depth > 0) depth -= 1;
            continue;
        }
        if (depth != 0) continue;
        if (c == '=') {
            const prev_is_operator = i > 0 and
                (t[i - 1] == '=' or t[i - 1] == '<' or
                    t[i - 1] == '>' or t[i - 1] == '!');
            const next_is_eq = i + 1 < t.len and t[i + 1] == '=';
            if (prev_is_operator or next_is_eq) continue;
            break;
        }
        if (c == ':') {
            colon_idx = i;
            break;
        }
    }
    const ci = colon_idx orelse return null;
    const after_colon = std.mem.trim(u8, t[ci + 1 ..], " \t\r\n");
    if (after_colon.len > 0 and after_colon[0] == '[') {
        const close = std.mem.indexOfScalar(u8, after_colon, ']') orelse return null;
        var end = close + 1;
        while (end < after_colon.len and
            (std.ascii.isAlphanumeric(after_colon[end]) or after_colon[end] == '_')) : (end += 1)
        {}
        if (end == close + 1) return null;
        return std.mem.trim(u8, after_colon[0..end], " \t\r\n");
    }
    var end: usize = 0;
    while (end < after_colon.len and std.ascii.isAlphanumeric(after_colon[end])) : (end += 1) {}
    if (end == 0) return null;
    const type_str = std.mem.trimRight(u8, after_colon[0..end], " \t\r\n");
    if (type_str.len == 0) return null;
    return type_str;
}

fn isSimpleName(text: []const u8) bool {
    if (text.len == 0) return false;
    if (!std.ascii.isAlphabetic(text[0]) and text[0] != '_') return false;
    for (text[1..]) |c| {
        if (!std.ascii.isAlphanumeric(c) and c != '_') return false;
    }
    return true;
}

fn findAssignOp(text: []const u8) ?usize {
    var depth: i32 = 0;
    var i: usize = text.len;
    while (i > 0) {
        i -= 1;
        const c = text[i];
        if (c == ')') depth += 1;
        if (c == '(') depth -= 1;
        if (depth != 0) continue;
        if (c != '=') continue;
        if (i > 0 and (text[i - 1] == '=' or text[i - 1] == '<' or text[i - 1] == '>' or text[i - 1] == '!')) continue;
        if (i + 1 < text.len and text[i + 1] == '=') continue;
        return i;
    }
    return null;
}

const CompoundParts = struct { idx: usize, op: BinOp };

fn findCompoundOp(text: []const u8) ?CompoundParts {
    var depth: i32 = 0;
    var i: usize = text.len;
    while (i > 0) {
        i -= 1;
        const c = text[i];
        if (c == ')') depth += 1;
        if (c == '(') depth -= 1;
        if (depth != 0) continue;
        if (c != '=') continue;
        if (i == 0 or i + 1 >= text.len or text[i + 1] == '=') continue;
        const op: ?BinOp = switch (text[i - 1]) {
            '+' => .add,
            '-' => .sub,
            '*' => .mul,
            '/' => .div,
            '%' => .mod,
            else => null,
        };
        if (op) |o| return .{ .idx = i - 1, .op = o };
    }
    return null;
}

fn findStringEnd(text: []const u8) ?usize {
    var i: usize = 1;
    while (i < text.len) : (i += 1) {
        if (text[i] == '\\') {
            i += 1;
            continue;
        }
        if (text[i] == '"') return i;
    }
    return null;
}

fn unescapeString(allocator: Allocator, raw: []const u8) ![]const u8 {
    var out = std.ArrayList(u8).init(allocator);
    var i: usize = 0;
    while (i < raw.len) : (i += 1) {
        if (raw[i] != '\\' or i + 1 >= raw.len) {
            try out.append(raw[i]);
            continue;
        }
        i += 1;
        switch (raw[i]) {
            'n' => try out.append('\n'),
            'r' => try out.append('\r'),
            't' => try out.append('\t'),
            '\\' => try out.append('\\'),
            '"' => try out.append('"'),
            '0' => try out.append(0),
            else => {
                try out.append('\\');
                try out.append(raw[i]);
            },
        }
    }
    return out.toOwnedSlice();
}

const BraceBlock = struct { body_start: usize, body_end: usize };

fn findBraceBlock(text: []const u8) ?BraceBlock {
    var i: usize = 0;
    while (i < text.len and text[i] != '{') : (i += 1) {}
    if (i >= text.len) return null;
    const body_start = i + 1;
    var depth: i32 = 1;
    i = body_start;
    while (i < text.len and depth > 0) {
        if (text[i] == '{') depth += 1;
        if (text[i] == '}') depth -= 1;
        i += 1;
    }
    const body_end = if (depth > 0) text.len else i - 1;
    if (body_start > body_end or body_end > text.len) return null;
    return .{ .body_start = body_start, .body_end = body_end };
}

const BinParts = struct { left: []const u8, right: []const u8 };

const IndexParts = struct { object: []const u8, index: []const u8 };

const StructLiteralParts = struct { name: []const u8, body: []const u8 };

/// Parses a complete numeric literal. Returns null when the text contains
/// anything else (e.g. `3 * x + 1`), so expressions starting with a digit are
/// not silently turned into a single literal.
fn parseNumericLiteral(text: []const u8) ?HirLiteral {
    const t = std.mem.trim(u8, text, " \t\r\n");
    if (t.len == 0) return null;
    var start: usize = 0;
    if (t[0] == '-' or t[0] == '+') start = 1;
    if (start >= t.len or !std.ascii.isDigit(t[start])) return null;
    for (t[start..]) |c| {
        if (!std.ascii.isDigit(c) and c != '.') return null;
    }
    if (std.mem.indexOfScalar(u8, t, '.') != null) {
        const v = std.fmt.parseFloat(f64, t) catch return null;
        return .{ .float = v };
    }
    const v = std.fmt.parseInt(i64, t, 10) catch return null;
    return .{ .int = v };
}

/// Removes `// ...` comments from a statement, ignoring `//` inside strings.
fn stripLineComments(allocator: Allocator, text: []const u8) ConvertError![]const u8 {
    if (std.mem.indexOf(u8, text, "//") == null and std.mem.indexOf(u8, text, "--") == null) return text;
    var out = std.ArrayList(u8).init(allocator);
    var in_str = false;
    var i: usize = 0;
    while (i < text.len) {
        const c = text[i];
        if (c == '"') {
            in_str = !in_str;
            try out.append(c);
            i += 1;
            continue;
        }
        if (!in_str and c == '/' and i + 1 < text.len and text[i + 1] == '/') {
            while (i < text.len and text[i] != '\n') : (i += 1) {}
            continue;
        }
        if (!in_str and c == '-' and i + 1 < text.len and text[i + 1] == '-') {
            while (i < text.len and text[i] != '\n') : (i += 1) {}
            continue;
        }
        try out.append(c);
        i += 1;
    }
    return try out.toOwnedSlice();
}

/// Recognises `Name { field: value, ... }` and returns the struct name and
/// the text inside the braces. Returns null for anything else.
fn parseStructLiteral(text: []const u8) ?StructLiteralParts {
    const t = std.mem.trim(u8, text, " \t\r\n");
    const open = std.mem.indexOfScalar(u8, t, '{') orelse return null;
    const name = std.mem.trim(u8, t[0..open], " \t\r\n");
    if (!isSimpleName(name)) return null;
    const close = findMatchingBrace(t, open) orelse return null;
    if (std.mem.trim(u8, t[close + 1 ..], " \t\r\n").len != 0) return null;
    return .{ .name = name, .body = t[open + 1 .. close] };
}

fn findMatchingBrace(text: []const u8, open: usize) ?usize {
    if (open >= text.len or text[open] != '{') return null;
    var depth: i32 = 0;
    var in_str = false;
    var i = open;
    while (i < text.len) : (i += 1) {
        const c = text[i];
        if (c == '"') in_str = !in_str;
        if (in_str) continue;
        if (c == '{') depth += 1;
        if (c == '}') {
            depth -= 1;
            if (depth == 0) return i;
        }
    }
    return null;
}

fn findIndexParts(text: []const u8) ?IndexParts {
    if (text.len < 3 or text[text.len - 1] != ']') return null;
    var depth: i32 = 0;
    var open: usize = 0;
    var in_str = false;
    for (text, 0..) |c, i| {
        if (c == '"') in_str = !in_str;
        if (in_str) continue;
        if (c == '[') {
            if (depth == 0) open = i;
            depth += 1;
        } else if (c == ']') {
            depth -= 1;
            if (depth == 0 and i == text.len - 1) {
                const object = std.mem.trim(u8, text[0..open], " \t\r\n");
                const index = std.mem.trim(u8, text[open + 1 .. i], " \t\r\n");
                return .{ .object = object, .index = index };
            }
        }
    }
    return null;
}

fn splitTopLevel(allocator: Allocator, text: []const u8, sep: u8) ![]const []const u8 {
    var parts = std.ArrayList([]const u8).init(allocator);
    var depth: i32 = 0;
    var in_str = false;
    var start: usize = 0;
    for (text, 0..) |c, i| {
        if (c == '"') in_str = !in_str;
        if (in_str) continue;
        if (c == '(' or c == '[' or c == '{') depth += 1;
        if (c == ')' or c == ']' or c == '}') depth -= 1;
        if (c == sep and depth == 0) {
            try parts.append(std.mem.trim(u8, text[start..i], " \t\r\n"));
            start = i + 1;
        }
    }
    const last = std.mem.trim(u8, text[start..], " \t\r\n");
    if (last.len > 0) try parts.append(last);
    return parts.toOwnedSlice();
}

fn findBinOp(expr: []const u8, op: []const u8) ?BinParts {
    var depth: i32 = 0;
    var i: usize = expr.len;
    while (i > 0) {
        i -= 1;
        if (expr[i] == ')') depth += 1;
        if (expr[i] == '(') depth -= 1;
        if (expr[i] == ']') depth += 1;
        if (expr[i] == '[') depth -= 1;
        if (expr[i] == '}') depth += 1;
        if (expr[i] == '{') depth -= 1;
        if (depth != 0) continue;
        if (i + op.len > expr.len) continue;
        if (!std.mem.eql(u8, expr[i .. i + op.len], op)) continue;
        if (i == 0) return null;
        if (i + op.len >= expr.len) return null;
        if (std.mem.eql(u8, op, "=") and i + 1 < expr.len and expr[i + 1] == '=') continue;
        if (std.mem.eql(u8, op, "!") and i + 1 < expr.len and expr[i + 1] == '=') continue;
        if (std.mem.eql(u8, op, "<") and i + 1 < expr.len and expr[i + 1] == '=') continue;
        if (std.mem.eql(u8, op, ">") and i + 1 < expr.len and expr[i + 1] == '=') continue;
        if (std.mem.eql(u8, op, "&") and i + 1 < expr.len and expr[i + 1] == '&') continue;
        if (std.mem.eql(u8, op, "|") and i + 1 < expr.len and expr[i + 1] == '|') continue;
        const left = std.mem.trim(u8, expr[0..i], " \t\r\n");
        const right = std.mem.trim(u8, expr[i + op.len ..], " \t\r\n");
        if (left.len > 0 and right.len > 0) return .{ .left = left, .right = right };
    }
    return null;
}

fn findParenEnd(line: []const u8, open: usize) ?usize {
    if (open >= line.len or line[open] != '(') return null;
    var depth: i32 = 0;
    var i = open;
    while (i < line.len) {
        if (line[i] == '(') depth += 1;
        if (line[i] == ')') {
            depth -= 1;
            if (depth == 0) return i;
        }
        if (line[i] == '"') {
            i += 1;
            while (i < line.len and line[i] != '"') : (i += 1) {}
        }
        i += 1;
    }
    return null;
}
