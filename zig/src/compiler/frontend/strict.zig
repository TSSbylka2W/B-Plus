const std = @import("std");

pub const Severity = enum { note, warning, @"error" };
pub const Stage = enum { lex, parse, sema, type, borrow, lower, codegen, link, io, internal };
pub const Safety = enum { safe, suggested };

pub const Span = struct {
    start: usize,
    end: usize,
    line: u32,
    column: u32,
    end_line: u32,
    end_column: u32,
};

pub const Edit = struct {
    start: usize,
    end: usize,
    text: []const u8,
};

pub const Fix = struct {
    title: []const u8,
    safety: Safety,
    edits: []const Edit,
};

pub const Related = struct {
    file: []const u8,
    span: Span,
    message: []const u8,
};

pub const Diagnostic = struct {
    id: u32,
    severity: Severity,
    stage: Stage,
    message: []const u8,
    file: []const u8,
    span: Span,
    expected: ?[]const u8 = null,
    found: ?[]const u8 = null,
    help: ?[]const u8 = null,
    fixes: []const Fix = &.{},
    related: []const Related = &.{},
    trace_id: ?[]const u8 = null,
};

const Line = struct {
    text: []const u8,
    offset: usize,
    number: u32,
};

const Decl = struct {
    name: []const u8,
    mutable: bool,
    explicit: bool,
    used: bool,
    name_offset: usize,
    type_name: ?[]const u8 = null,
};

const Function = struct {
    name: []const u8,
    return_type: ?[]const u8,
    body_start: usize,
    body_end: usize,
};

const Checker = struct {
    allocator: std.mem.Allocator,
    source: []const u8,
    file: []const u8,
    diagnostics: std.ArrayList(Diagnostic),

    fn init(allocator: std.mem.Allocator, source: []const u8, file: []const u8) Checker {
        return .{
            .allocator = allocator,
            .source = source,
            .file = file,
            .diagnostics = std.ArrayList(Diagnostic).init(allocator),
        };
    }

    fn deinit(self: *Checker) void {
        self.diagnostics.deinit();
    }

    fn push(self: *Checker, diagnostic: Diagnostic) void {
        self.diagnostics.append(diagnostic) catch {};
    }

    fn spanAt(self: *const Checker, start: usize, end: usize) Span {
        const safe_start = @min(start, self.source.len);
        const safe_end = @min(@max(end, safe_start), self.source.len);
        const begin = position(self.source, safe_start);
        const finish = position(self.source, safe_end);
        return .{
            .start = safe_start,
            .end = safe_end,
            .line = begin.line,
            .column = begin.column,
            .end_line = finish.line,
            .end_column = finish.column,
        };
    }

    fn add(
        self: *Checker,
        id: u32,
        severity: Severity,
        stage: Stage,
        message: []const u8,
        start: usize,
        end: usize,
        help: ?[]const u8,
    ) void {
        self.push(.{
            .id = id,
            .severity = severity,
            .stage = stage,
            .message = message,
            .file = self.file,
            .span = self.spanAt(start, end),
            .help = help,
        });
    }

    fn checkFunction(self: *Checker, function: Function, lines: []const Line) !void {
        var declarations = std.StringHashMap(Decl).init(self.allocator);
        defer declarations.deinit();

        var has_return = false;
        var index = function.body_start;
        while (index < function.body_end) : (index += 1) {
            const line = lines[index];
            const trimmed = std.mem.trim(u8, line.text, " \t\r");
            if (trimmed.len == 0) continue;
            if (std.mem.startsWith(u8, trimmed, "//")) continue;

            try self.checkCondition(trimmed, line, &declarations);
            try self.checkDivisionByZero(trimmed);

            var declared_offset: ?usize = null;
            if (std.mem.startsWith(u8, trimmed, "let ")) {
                declared_offset = try self.checkDeclaration(trimmed, line, &declarations);
            } else if (!std.mem.startsWith(u8, trimmed, "for ")) {
                try self.checkAssignment(trimmed, line, &declarations);
            }

            if (hasToken(trimmed, "return")) has_return = true;
            markUsages(trimmed, &declarations, declared_offset);
        }

        try self.checkUnused(function, &declarations, lines);
        try self.checkReturn(function, has_return, lines);
    }

    fn checkCondition(
        self: *Checker,
        trimmed: []const u8,
        line: Line,
        declarations: *std.StringHashMap(Decl),
    ) !void {
        var rest = trimmed;
        if (std.mem.startsWith(u8, rest, "else ")) rest = std.mem.trim(u8, rest[5..], " \t");
        if (!std.mem.startsWith(u8, rest, "if ") and !std.mem.startsWith(u8, rest, "while ")) return;

        const keyword_len: usize = if (std.mem.startsWith(u8, rest, "if ")) 3 else 6;
        const after = rest[keyword_len..];
        const brace = std.mem.indexOfScalar(u8, after, '{') orelse after.len;
        const condition = std.mem.trim(u8, after[0..brace], " \t");
        if (condition.len == 0) return;
        if (isBoolExpression(condition)) return;
        if (isBoolIdentifier(condition, declarations)) return;

        const message = try std.fmt.allocPrint(self.allocator, "condition must be bool, found '{s}'", .{condition});
        const help = try std.fmt.allocPrint(self.allocator, "compare explicitly, for example '{s} != 0' or '{s} != nil'", .{ condition, condition });
        const start = @intFromPtr(condition.ptr) - @intFromPtr(self.source.ptr);
        self.add(205, .@"error", .type, message, start, start + condition.len, help);
        _ = line;
    }

    fn checkDeclaration(
        self: *Checker,
        trimmed: []const u8,
        line: Line,
        declarations: *std.StringHashMap(Decl),
    ) !?usize {
        var rest = std.mem.trim(u8, trimmed[4..], " \t");
        var mutable = false;
        if (std.mem.startsWith(u8, rest, "mut ")) {
            mutable = true;
            rest = std.mem.trim(u8, rest[4..], " \t");
        }

        const name_len = identifierLength(rest);
        if (name_len == 0) return null;
        const name = rest[0..name_len];
        const name_offset = @intFromPtr(name.ptr) - @intFromPtr(self.source.ptr);
        const type_name = annotationType(rest[name_len..]);

        if (declarations.get(name)) |previous| {
            const message = try std.fmt.allocPrint(self.allocator, "'{s}' is already declared in this function", .{name});
            self.push(.{
                .id = 102,
                .severity = .@"error",
                .stage = .sema,
                .message = message,
                .file = self.file,
                .span = self.spanAt(name_offset, name_offset + name.len),
                .help = "rename the variable or remove the duplicate declaration",
                .related = try self.related(previous.name_offset, previous.name),
            });
            return name_offset;
        }

        declarations.put(name, .{
            .name = name,
            .mutable = mutable,
            .explicit = true,
            .used = false,
            .name_offset = name_offset,
            .type_name = type_name,
        }) catch {};

        if (type_name) |declared_type| {
            if (assignmentIndex(rest)) |eq| {
                var rhs = std.mem.trim(u8, rest[eq + 1 ..], " \t");
                if (rhs.len > 0 and rhs[rhs.len - 1] == ';') rhs = std.mem.trimRight(u8, rhs[0 .. rhs.len - 1], " \t");
                if (rhs.len > 0) {
                    const before = self.diagnostics.items.len;
                    try self.checkConversion(declared_type, rhs);
                    if (self.diagnostics.items.len > before) {
                        if (declarations.getPtr(name)) |declaration| declaration.used = true;
                    }
                }
            }
        }

        _ = line;
        return name_offset;
    }

    fn checkConversion(self: *Checker, declared_type: []const u8, rhs: []const u8) !void {
        const rhs_offset = @intFromPtr(rhs.ptr) - @intFromPtr(self.source.ptr);
        const rhs_is_string = rhs.len >= 2 and rhs[0] == '"';
        const rhs_is_float = isFloatLiteral(rhs);
        const rhs_is_integer = isIntegerLiteral(rhs);

        if (isNumericType(declared_type) and rhs_is_string) {
            try self.reportConversion(declared_type, "string", rhs_offset, rhs.len);
            return;
        }
        if (isStringType(declared_type) and (rhs_is_float or rhs_is_integer)) {
            try self.reportConversion(declared_type, "number", rhs_offset, rhs.len);
            return;
        }
        if (isIntegerType(declared_type) and rhs_is_float) {
            try self.reportConversion(declared_type, "float", rhs_offset, rhs.len);
            return;
        }
        if (isIntegerType(declared_type) and rhs_is_integer) {
            const range_value = integerRange(declared_type) orelse return;
            const value = std.fmt.parseInt(i128, rhs, 10) catch return;
            if (value < range_value.min or value > range_value.max) {
                const message = try std.fmt.allocPrint(self.allocator, "literal '{s}' does not fit in '{s}'", .{ rhs, declared_type });
                const help = try std.fmt.allocPrint(self.allocator, "use a wider type or a literal in [{d}, {d}]", .{ range_value.min, range_value.max });
                self.add(208, .@"error", .type, message, rhs_offset, rhs_offset + rhs.len, help);
            }
        }
    }

    fn reportConversion(self: *Checker, declared_type: []const u8, found: []const u8, offset: usize, length: usize) !void {
        const message = try std.fmt.allocPrint(self.allocator, "cannot convert '{s}' to '{s}' implicitly", .{ found, declared_type });
        const help = try std.fmt.allocPrint(self.allocator, "use an explicit conversion to '{s}'", .{declared_type});
        self.push(.{
            .id = 207,
            .severity = .@"error",
            .stage = .type,
            .message = message,
            .file = self.file,
            .span = self.spanAt(offset, offset + length),
            .expected = declared_type,
            .found = found,
            .help = help,
        });
    }

    fn checkDivisionByZero(self: *Checker, trimmed: []const u8) !void {
        var in_string = false;
        var index: usize = 0;
        while (index < trimmed.len) : (index += 1) {
            const byte = trimmed[index];
            if (byte == '"') {
                in_string = !in_string;
                continue;
            }
            if (in_string) continue;
            if (byte != '/' and byte != '%') continue;
            if (byte == '/' and index + 1 < trimmed.len and trimmed[index + 1] == '/') return;
            if (index + 1 < trimmed.len and (trimmed[index + 1] == '=' or trimmed[index + 1] == '/')) continue;

            var scan = index + 1;
            while (scan < trimmed.len and (trimmed[scan] == ' ' or trimmed[scan] == '\t')) : (scan += 1) {}
            if (scan >= trimmed.len or trimmed[scan] != '0') continue;
            if (scan + 1 < trimmed.len) {
                const next = trimmed[scan + 1];
                if ((next >= '0' and next <= '9') or next == '.' or next == 'x' or next == 'X' or isIdentifierContinue(next)) continue;
            }

            const start = @intFromPtr(trimmed[index..].ptr) - @intFromPtr(self.source.ptr);
            const end = @intFromPtr(trimmed[scan..].ptr) - @intFromPtr(self.source.ptr) + 1;
            self.add(309, .@"error", .type, "division or modulo by zero", start, end, "guard the divisor or use a non-zero value");
            index = scan;
        }
    }

    fn checkAssignment(
        self: *Checker,
        trimmed: []const u8,
        line: Line,
        declarations: *std.StringHashMap(Decl),
    ) !void {
        const eq = assignmentIndex(trimmed) orelse return;
        const lhs = std.mem.trim(u8, trimmed[0..eq], " \t");
        if (identifierLength(lhs) != lhs.len) return;
        if (lhs.len == 0) return;

        const name_offset = @intFromPtr(lhs.ptr) - @intFromPtr(self.source.ptr);
        var rhs = std.mem.trim(u8, trimmed[eq + 1 ..], " \t");
        if (rhs.len > 0 and rhs[rhs.len - 1] == ';') rhs = std.mem.trimRight(u8, rhs[0 .. rhs.len - 1], " \t");
        if (rhs.len == lhs.len and std.mem.eql(u8, rhs, lhs)) {
            const message = try std.fmt.allocPrint(self.allocator, "self-assignment to '{s}' has no effect", .{lhs});
            self.push(.{
                .id = 311,
                .severity = .@"error",
                .stage = .borrow,
                .message = message,
                .file = self.file,
                .span = self.spanAt(name_offset, name_offset + lhs.len),
                .help = "assign a different value or remove the statement",
            });
        }

        if (declarations.getPtr(lhs)) |declaration| {
            declaration.used = true;
            if (!declaration.mutable) {
                const message = try std.fmt.allocPrint(self.allocator, "cannot assign to immutable '{s}'", .{lhs});
                const help = try std.fmt.allocPrint(self.allocator, "declare it with 'let mut {s}'", .{lhs});
                self.push(.{
                    .id = 306,
                    .severity = .@"error",
                    .stage = .borrow,
                    .message = message,
                    .file = self.file,
                    .span = self.spanAt(name_offset, name_offset + lhs.len),
                    .help = help,
                    .fixes = if (declaration.explicit) try self.makeMutableFix(declaration.name_offset) else &.{},
                });
            }
        } else {
            declarations.put(lhs, .{
                .name = lhs,
                .mutable = true,
                .explicit = false,
                .used = true,
                .name_offset = name_offset,
            }) catch {};
        }
        _ = line;
    }

    fn checkUnused(
        self: *Checker,
        function: Function,
        declarations: *std.StringHashMap(Decl),
        lines: []const Line,
    ) !void {
        _ = function;
        _ = lines;
        var iterator = declarations.iterator();
        while (iterator.next()) |entry| {
            const declaration = entry.value_ptr.*;
            if (!declaration.explicit or declaration.used) continue;
            const message = try std.fmt.allocPrint(self.allocator, "unused variable '{s}'", .{declaration.name});
            self.push(.{
                .id = 105,
                .severity = .@"error",
                .stage = .sema,
                .message = message,
                .file = self.file,
                .span = self.spanAt(declaration.name_offset, declaration.name_offset + declaration.name.len),
                .help = "use it or remove the declaration",
            });
        }
    }

    fn checkReturn(self: *Checker, function: Function, has_return: bool, lines: []const Line) !void {
        const return_type = function.return_type orelse return;
        if (std.mem.eql(u8, return_type, "void")) return;
        if (has_return) return;
        const message = try std.fmt.allocPrint(
            self.allocator,
            "function '{s}' must return '{s}' on all paths",
            .{ function.name, return_type },
        );
        const offset = if (function.body_start < lines.len) lines[function.body_start].offset else self.source.len;
        self.add(203, .@"error", .type, message, offset, offset, "add a return statement or change the return type");
    }

    fn makeMutableFix(self: *Checker, offset: usize) ![]const Fix {
        const edits = try self.allocator.alloc(Edit, 1);
        edits[0] = .{ .start = offset, .end = offset, .text = "mut " };
        const fixes = try self.allocator.alloc(Fix, 1);
        fixes[0] = .{ .title = "make binding mutable", .safety = .safe, .edits = edits };
        return fixes;
    }

    fn related(self: *Checker, offset: usize, name: []const u8) ![]const Related {
        const items = try self.allocator.alloc(Related, 1);
        items[0] = .{
            .file = self.file,
            .span = self.spanAt(offset, offset + name.len),
            .message = "previous declaration is here",
        };
        return items;
    }
};

pub fn checkSource(allocator: std.mem.Allocator, source: []const u8, file: []const u8) ![]Diagnostic {
    const lines = try splitLines(allocator, source);
    defer allocator.free(lines);

    var checker = Checker.init(allocator, source, file);
    defer checker.deinit();

    var index: usize = 0;
    while (index < lines.len) : (index += 1) {
        const header = parseFunctionHeader(lines[index].text) orelse continue;
        const body_start = index + 1;
        var depth: i32 = 0;
        var scan = index;
        var opened = false;
        var body_end = lines.len;
        while (scan < lines.len) : (scan += 1) {
            const delta = braceDelta(lines[scan].text);
            depth += delta;
            if (delta > 0) opened = true;
            if (opened and depth <= 0) {
                body_end = scan;
                break;
            }
        }
        const function = Function{
            .name = header.name,
            .return_type = header.return_type,
            .body_start = body_start,
            .body_end = body_end,
        };
        try checker.checkFunction(function, lines);
        if (body_end > index) index = body_end;
    }

    return checker.diagnostics.toOwnedSlice();
}

const Header = struct {
    name: []const u8,
    return_type: ?[]const u8,
};

fn parseFunctionHeader(line: []const u8) ?Header {
    var trimmed = std.mem.trim(u8, line, " \t\r");
    if (std.mem.startsWith(u8, trimmed, "pub ")) trimmed = std.mem.trim(u8, trimmed[4..], " \t");
    if (!std.mem.startsWith(u8, trimmed, "fn ")) return null;

    const rest = std.mem.trim(u8, trimmed[3..], " \t");
    const name_len = identifierLength(rest);
    if (name_len == 0) return null;
    const name = rest[0..name_len];

    var return_type: ?[]const u8 = null;
    if (std.mem.indexOf(u8, rest, "->")) |arrow| {
        var tail = std.mem.trim(u8, rest[arrow + 2 ..], " \t");
        if (std.mem.indexOfScalar(u8, tail, '{')) |brace| tail = std.mem.trim(u8, tail[0..brace], " \t");
        if (tail.len > 0) return_type = tail;
    }
    return .{ .name = name, .return_type = return_type };
}

fn splitLines(allocator: std.mem.Allocator, source: []const u8) ![]Line {
    var lines = std.ArrayList(Line).init(allocator);
    var offset: usize = 0;
    var number: u32 = 1;
    while (offset <= source.len) {
        const end = std.mem.indexOfScalarPos(u8, source, offset, '\n') orelse source.len;
        var text = source[offset..end];
        if (text.len > 0 and text[text.len - 1] == '\r') text = text[0 .. text.len - 1];
        try lines.append(.{ .text = text, .offset = offset, .number = number });
        if (end == source.len) break;
        offset = end + 1;
        number += 1;
    }
    return lines.toOwnedSlice();
}

fn identifierLength(text: []const u8) usize {
    if (text.len == 0) return 0;
    if (!isIdentifierStart(text[0])) return 0;
    var index: usize = 1;
    while (index < text.len and isIdentifierContinue(text[index])) : (index += 1) {}
    return index;
}

fn isIdentifierStart(byte: u8) bool {
    return (byte >= 'a' and byte <= 'z') or (byte >= 'A' and byte <= 'Z') or byte == '_';
}

fn isIdentifierContinue(byte: u8) bool {
    return isIdentifierStart(byte) or (byte >= '0' and byte <= '9');
}

fn assignmentIndex(line: []const u8) ?usize {
    var in_string = false;
    var index: usize = 0;
    while (index < line.len) : (index += 1) {
        const byte = line[index];
        if (byte == '"') {
            in_string = !in_string;
            continue;
        }
        if (in_string) continue;
        if (byte != '=') continue;
        const next = if (index + 1 < line.len) line[index + 1] else 0;
        const previous = if (index > 0) line[index - 1] else 0;
        if (next == '=' or next == '>') continue;
        if (previous == '=' or previous == '!' or previous == '<' or previous == '>') continue;
        return index;
    }
    return null;
}

fn hasToken(line: []const u8, token: []const u8) bool {
    var in_string = false;
    var index: usize = 0;
    while (index < line.len) : (index += 1) {
        if (line[index] == '"') {
            in_string = !in_string;
            continue;
        }
        if (in_string) continue;
        if (!isIdentifierStart(line[index])) continue;
        const length = identifierLength(line[index..]);
        if (length == token.len and std.mem.eql(u8, line[index .. index + length], token)) return true;
        index += length - 1;
    }
    return false;
}

fn markUsages(line: []const u8, declarations: *std.StringHashMap(Decl), skip_offset: ?usize) void {
    var in_string = false;
    var index: usize = 0;
    while (index < line.len) : (index += 1) {
        if (line[index] == '"') {
            in_string = !in_string;
            continue;
        }
        if (in_string) continue;
        if (!isIdentifierStart(line[index])) continue;
        const length = identifierLength(line[index..]);
        const token = line[index .. index + length];
        if (declarations.getPtr(token)) |declaration| {
            if (skip_offset == null or declaration.name_offset != skip_offset.?) declaration.used = true;
        }
        index += length - 1;
    }
}

fn isBoolExpression(condition: []const u8) bool {
    const markers = [_][]const u8{
        "==", "!=", "<=", ">=", "<", ">", " and ", " or ", "not ", "true", "false", " is ", " in ",
    };
    for (markers) |marker| {
        if (std.mem.indexOf(u8, condition, marker) != null) return true;
    }
    const trimmed = std.mem.trim(u8, condition, " \t");
    return std.mem.endsWith(u8, trimmed, ")");
}

fn isBoolIdentifier(condition: []const u8, declarations: *std.StringHashMap(Decl)) bool {
    if (identifierLength(condition) != condition.len) return false;
    const declaration = declarations.get(condition) orelse return false;
    const type_name = declaration.type_name orelse return false;
    return std.mem.eql(u8, type_name, "bool");
}

fn annotationType(text: []const u8) ?[]const u8 {
    const left = std.mem.trimLeft(u8, text, " \t");
    if (left.len == 0 or left[0] != ':') return null;
    const rest = std.mem.trimLeft(u8, left[1..], " \t");
    if (rest.len == 0) return null;
    const end = std.mem.indexOfAny(u8, rest, " =\t\r") orelse rest.len;
    if (end == 0) return null;
    return rest[0..end];
}

const IntRange = struct {
    min: i128,
    max: i128,
};

fn integerRange(type_name: []const u8) ?IntRange {
    if (std.mem.eql(u8, type_name, "i8")) return .{ .min = -128, .max = 127 };
    if (std.mem.eql(u8, type_name, "i16")) return .{ .min = -32768, .max = 32767 };
    if (std.mem.eql(u8, type_name, "i32")) return .{ .min = -2147483648, .max = 2147483647 };
    if (std.mem.eql(u8, type_name, "i64") or std.mem.eql(u8, type_name, "int")) return .{ .min = std.math.minInt(i64), .max = std.math.maxInt(i64) };
    if (std.mem.eql(u8, type_name, "u8")) return .{ .min = 0, .max = 255 };
    if (std.mem.eql(u8, type_name, "u16")) return .{ .min = 0, .max = 65535 };
    if (std.mem.eql(u8, type_name, "u32")) return .{ .min = 0, .max = 4294967295 };
    if (std.mem.eql(u8, type_name, "u64")) return .{ .min = 0, .max = std.math.maxInt(u64) };
    return null;
}

fn isIntegerType(type_name: []const u8) bool {
    return integerRange(type_name) != null;
}

fn isFloatType(type_name: []const u8) bool {
    return std.mem.eql(u8, type_name, "f32") or std.mem.eql(u8, type_name, "f64");
}

fn isStringType(type_name: []const u8) bool {
    return std.mem.eql(u8, type_name, "string") or std.mem.eql(u8, type_name, "String") or std.mem.eql(u8, type_name, "str");
}

fn isNumericType(type_name: []const u8) bool {
    return isIntegerType(type_name) or isFloatType(type_name);
}

fn isIntegerLiteral(text: []const u8) bool {
    var value = text;
    if (value.len > 0 and (value[0] == '-' or value[0] == '+')) value = value[1..];
    if (value.len == 0) return false;
    for (value) |byte| {
        if (byte < '0' or byte > '9') return false;
    }
    return true;
}

fn isFloatLiteral(text: []const u8) bool {
    var value = text;
    if (value.len > 0 and (value[0] == '-' or value[0] == '+')) value = value[1..];
    if (value.len == 0) return false;
    var has_digit = false;
    var has_dot = false;
    var has_exponent = false;
    for (value) |byte| {
        if (byte >= '0' and byte <= '9') {
            has_digit = true;
            continue;
        }
        if (byte == '.') {
            has_dot = true;
            continue;
        }
        if (byte == 'e' or byte == 'E') {
            has_exponent = true;
            continue;
        }
        if ((byte == '+' or byte == '-') and has_exponent) continue;
        return false;
    }
    return has_digit and (has_dot or has_exponent);
}

pub fn sortDiagnostics(diagnostics: []Diagnostic) void {
    std.sort.insertion(Diagnostic, diagnostics, {}, lessThanDiagnostic);
}

fn lessThanDiagnostic(_: void, a: Diagnostic, b: Diagnostic) bool {
    if (a.span.start != b.span.start) return a.span.start < b.span.start;
    if (a.id != b.id) return a.id < b.id;
    return a.span.end < b.span.end;
}

fn braceDelta(line: []const u8) i32 {
    var delta: i32 = 0;
    var in_string = false;
    var escaped = false;
    for (line) |byte| {
        if (escaped) {
            escaped = false;
            continue;
        }
        if (in_string and byte == '\\') {
            escaped = true;
            continue;
        }
        if (byte == '"') {
            in_string = !in_string;
            continue;
        }
        if (in_string) continue;
        if (byte == '{') delta += 1;
        if (byte == '}') delta -= 1;
    }
    return delta;
}

const Position = struct {
    line: u32,
    column: u32,
};

fn position(source: []const u8, offset: usize) Position {
    var line: u32 = 1;
    var column: u32 = 1;
    var index: usize = 0;
    while (index < offset and index < source.len) : (index += 1) {
        if (source[index] == '\n') {
            line += 1;
            column = 1;
        } else if ((source[index] & 0xC0) != 0x80) {
            column += 1;
        }
    }
    return .{ .line = line, .column = column };
}

pub fn renderHuman(writer: anytype, diagnostics: []const Diagnostic) !void {
    for (diagnostics) |diagnostic| {
        try writer.print("{s}:{d}:{d}: {s}[E{d:0>4}]: {s}\n", .{
            diagnostic.file,
            diagnostic.span.line,
            diagnostic.span.column,
            @tagName(diagnostic.severity),
            diagnostic.id,
            diagnostic.message,
        });
        if (diagnostic.help) |help| try writer.print("  help: {s}\n", .{help});
    }
    try writer.print("{d} diagnostic(s)\n", .{diagnostics.len});
}

pub fn renderAgent(
    writer: anytype,
    diagnostics: []const Diagnostic,
    file: []const u8,
    target: []const u8,
    max_errors: usize,
) !void {
    try writer.writeAll("{\"schema\":\"bpc.meta/1\",\"version\":\"0.1.0\",\"target\":");
    try writeJsonString(writer, target);
    try writer.writeAll(",\"file\":");
    try writeJsonString(writer, file);
    try writer.print(",\"max_errors\":{d}}}\n", .{max_errors});

    const limit = @min(diagnostics.len, max_errors);
    for (diagnostics[0..limit]) |diagnostic| {
        try renderDiagnostic(writer, diagnostic);
        try writer.writeByte('\n');
    }

    var errors: usize = 0;
    var warnings: usize = 0;
    var notes: usize = 0;
    for (diagnostics) |diagnostic| {
        switch (diagnostic.severity) {
            .@"error" => errors += 1,
            .warning => warnings += 1,
            .note => notes += 1,
        }
    }
    try writer.print(
        "{{\"schema\":\"bpc.summary/1\",\"errors\":{d},\"warnings\":{d},\"notes\":{d},\"elapsed_ms\":0,\"truncated\":{s},\"exit_code\":{d}}}\n",
        .{ errors, warnings, notes, if (diagnostics.len > limit) "true" else "false", if (errors > 0 or warnings > 0) @as(u8, 1) else @as(u8, 0) },
    );
}

pub fn renderJson(
    writer: anytype,
    diagnostics: []const Diagnostic,
    file: []const u8,
    target: []const u8,
    max_errors: usize,
) !void {
    try writer.writeAll("{\"schema\":\"bpc.report/1\",\"meta\":{\"schema\":\"bpc.meta/1\",\"version\":\"0.1.0\",\"target\":");
    try writeJsonString(writer, target);
    try writer.writeAll(",\"file\":");
    try writeJsonString(writer, file);
    try writer.print(",\"max_errors\":{d}}},\"diagnostics\":[", .{max_errors});

    const limit = @min(diagnostics.len, max_errors);
    for (diagnostics[0..limit], 0..) |diagnostic, index| {
        if (index > 0) try writer.writeByte(',');
        try renderDiagnostic(writer, diagnostic);
    }
    try writer.writeAll("],\"summary\":{\"schema\":\"bpc.summary/1\",");

    var errors: usize = 0;
    var warnings: usize = 0;
    var notes: usize = 0;
    for (diagnostics) |diagnostic| {
        switch (diagnostic.severity) {
            .@"error" => errors += 1,
            .warning => warnings += 1,
            .note => notes += 1,
        }
    }
    try writer.print(
        "\"errors\":{d},\"warnings\":{d},\"notes\":{d},\"elapsed_ms\":0,\"truncated\":{s},\"exit_code\":{d}}}}}\n",
        .{ errors, warnings, notes, if (diagnostics.len > limit) "true" else "false", if (errors > 0 or warnings > 0) @as(u8, 1) else @as(u8, 0) },
    );
}

fn renderDiagnostic(writer: anytype, diagnostic: Diagnostic) !void {
    try writer.writeAll("{\"schema\":\"bpc.diagnostic/1\",\"id\":\"E");
    try writer.print("{d:0>4}", .{diagnostic.id});
    try writer.writeAll("\",\"severity\":\"");
    try writer.writeAll(@tagName(diagnostic.severity));
    try writer.writeAll("\",\"stage\":\"");
    try writer.writeAll(@tagName(diagnostic.stage));
    try writer.writeAll("\",\"message\":");
    try writeJsonString(writer, diagnostic.message);
    try writer.writeAll(",\"file\":");
    try writeJsonString(writer, diagnostic.file);
    try writer.print(
        ",\"span\":{{\"start\":{d},\"end\":{d},\"line\":{d},\"column\":{d},\"end_line\":{d},\"end_column\":{d}}}",
        .{ diagnostic.span.start, diagnostic.span.end, diagnostic.span.line, diagnostic.span.column, diagnostic.span.end_line, diagnostic.span.end_column },
    );
    if (diagnostic.expected) |value| {
        try writer.writeAll(",\"expected\":");
        try writeJsonString(writer, value);
    }
    if (diagnostic.found) |value| {
        try writer.writeAll(",\"found\":");
        try writeJsonString(writer, value);
    }
    if (diagnostic.help) |value| {
        try writer.writeAll(",\"help\":");
        try writeJsonString(writer, value);
    }
    if (diagnostic.trace_id) |value| {
        try writer.writeAll(",\"trace_id\":");
        try writeJsonString(writer, value);
    }
    if (diagnostic.fixes.len > 0) {
        try writer.writeAll(",\"fixes\":[");
        for (diagnostic.fixes, 0..) |fix, fix_index| {
            if (fix_index > 0) try writer.writeByte(',');
            try writer.writeAll("{\"title\":");
            try writeJsonString(writer, fix.title);
            try writer.writeAll(",\"safety\":\"");
            try writer.writeAll(@tagName(fix.safety));
            try writer.writeAll("\",\"edits\":[");
            for (fix.edits, 0..) |edit, edit_index| {
                if (edit_index > 0) try writer.writeByte(',');
                try writer.print("{{\"start\":{d},\"end\":{d},\"text\":", .{ edit.start, edit.end });
                try writeJsonString(writer, edit.text);
                try writer.writeByte('}');
            }
            try writer.writeAll("]}");
        }
        try writer.writeByte(']');
    }
    if (diagnostic.related.len > 0) {
        try writer.writeAll(",\"related\":[");
        for (diagnostic.related, 0..) |related, related_index| {
            if (related_index > 0) try writer.writeByte(',');
            try writer.writeAll("{\"file\":");
            try writeJsonString(writer, related.file);
            try writer.print(
                ",\"span\":{{\"start\":{d},\"end\":{d},\"line\":{d},\"column\":{d},\"end_line\":{d},\"end_column\":{d}}},\"message\":",
                .{ related.span.start, related.span.end, related.span.line, related.span.column, related.span.end_line, related.span.end_column },
            );
            try writeJsonString(writer, related.message);
            try writer.writeByte('}');
        }
        try writer.writeByte(']');
    }
    try writer.writeAll(",\"docs\":");
    const docs = docsFor(diagnostic.id);
    try writeJsonString(writer, docs);
    try writer.writeAll("}");
}

fn docsFor(id: u32) []const u8 {
    return switch (id) {
        102 => "AGENTS/ERROR_CODES.md#E0102",
        105 => "AGENTS/ERROR_CODES.md#E0105",
        203 => "AGENTS/ERROR_CODES.md#E0203",
        205 => "AGENTS/ERROR_CODES.md#E0205",
        207 => "AGENTS/ERROR_CODES.md#E0207",
        208 => "AGENTS/ERROR_CODES.md#E0208",
        306 => "AGENTS/ERROR_CODES.md#E0306",
        309 => "AGENTS/ERROR_CODES.md#E0309",
        311 => "AGENTS/ERROR_CODES.md#E0311",
        else => "AGENTS/ERROR_CODES.md",
    };
}

fn writeJsonString(writer: anytype, value: []const u8) !void {
    try writer.writeByte('"');
    for (value) |byte| {
        switch (byte) {
            '"' => try writer.writeAll("\\\""),
            '\\' => try writer.writeAll("\\\\"),
            '\n' => try writer.writeAll("\\n"),
            '\r' => try writer.writeAll("\\r"),
            '\t' => try writer.writeAll("\\t"),
            else => {
                if (byte < 0x20) {
                    try writer.print("\\u{x:0>4}", .{byte});
                } else {
                    try writer.writeByte(byte);
                }
            },
        }
    }
    try writer.writeByte('"');
}
