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
        const header_delta = braceDelta(lines[index].text);
        const same_line_body = header_delta == 0 and std.mem.indexOfScalar(u8, lines[index].text, '{') != null;
        var body_start = index + 1;
        if (same_line_body) body_start = index;
        var depth: i32 = 0;
        var scan = index;
        var opened = false;
        var body_end = lines.len;
        if (same_line_body) {
            body_end = index + 1;
        } else {
            while (scan < lines.len) : (scan += 1) {
                const delta = braceDelta(lines[scan].text);
                depth += delta;
                if (delta > 0) opened = true;
                if (opened and depth <= 0) {
                    body_end = scan;
                    break;
                }
            }
        }
        const function = Function{
            .name = header.name,
            .return_type = header.return_type,
            .body_start = body_start,
            .body_end = body_end,
        };
        try checker.checkFunction(function, lines);
        if (!same_line_body and body_end > index) index = body_end;
    }

    try analyzeTokens(&checker);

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

    var index = name_len;
    if (index < rest.len and rest[index] == '(') {
        var depth: i32 = 0;
        while (index < rest.len) : (index += 1) {
            if (rest[index] == '(') {
                depth += 1;
            } else if (rest[index] == ')') {
                depth -= 1;
                if (depth == 0) {
                    index += 1;
                    break;
                }
            }
        }
    }
    const tail = std.mem.trimLeft(u8, rest[index..], " \t");
    var return_type: ?[]const u8 = null;
    var type_text: ?[]const u8 = null;
    if (std.mem.startsWith(u8, tail, "->")) {
        type_text = std.mem.trimLeft(u8, tail[2..], " \t");
    } else if (tail.len > 0 and tail[0] == ':') {
        type_text = std.mem.trimLeft(u8, tail[1..], " \t");
    }
    if (type_text) |candidate| {
        var end = std.mem.indexOfAny(u8, candidate, " {\t\r") orelse candidate.len;
        if (end == 0) {
            end = candidate.len;
        }
        const value = std.mem.trim(u8, candidate[0..end], " \t");
        if (value.len > 0) return_type = value;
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

const TokKind = enum { ident, number, string, symbol };

const Tok = struct {
    kind: TokKind,
    start: usize,
    end: usize,
    line: u32 = 0,
};

fn tokText(source: []const u8, tok: Tok) []const u8 {
    return source[tok.start..tok.end];
}

fn isSymbolText(source: []const u8, tok: Tok, text: []const u8) bool {
    return tok.kind == .symbol and std.mem.eql(u8, tokText(source, tok), text);
}

fn isIdentStartByte(byte: u8) bool {
    return (byte >= 'a' and byte <= 'z') or (byte >= 'A' and byte <= 'Z') or byte == '_';
}

fn isIdentByte(byte: u8) bool {
    return isIdentStartByte(byte) or (byte >= '0' and byte <= '9');
}

fn tokenize(allocator: std.mem.Allocator, source: []const u8) ![]Tok {
    var tokens = std.ArrayList(Tok).init(allocator);
    errdefer tokens.deinit();
    var index: usize = 0;
    while (index < source.len) {
        const byte = source[index];
        if (byte == ' ' or byte == '\t' or byte == '\r' or byte == '\n') {
            index += 1;
            continue;
        }
        if (byte == '/' and index + 1 < source.len and source[index + 1] == '/') {
            while (index < source.len and source[index] != '\n') index += 1;
            continue;
        }
        if (byte == '-' and index + 1 < source.len and source[index + 1] == '-') {
            while (index < source.len and source[index] != '\n') index += 1;
            continue;
        }
        if (byte == '/' and index + 1 < source.len and source[index + 1] == '*') {
            index += 2;
            while (index + 1 < source.len and !(source[index] == '*' and source[index + 1] == '/')) index += 1;
            index = @min(index + 2, source.len);
            continue;
        }
        if (byte == '"') {
            const start = index;
            index += 1;
            while (index < source.len) {
                if (source[index] == '\\' and index + 1 < source.len) {
                    index += 2;
                    continue;
                }
                if (source[index] == '"') {
                    index += 1;
                    break;
                }
                index += 1;
            }
            try tokens.append(.{ .kind = .string, .start = start, .end = index });
            continue;
        }
        if (isIdentStartByte(byte)) {
            const start = index;
            index += 1;
            while (index < source.len and isIdentByte(source[index])) index += 1;
            try tokens.append(.{ .kind = .ident, .start = start, .end = index });
            continue;
        }
        if (byte >= '0' and byte <= '9') {
            const start = index;
            index += 1;
            while (index < source.len and (isIdentByte(source[index]) or source[index] == '.')) index += 1;
            try tokens.append(.{ .kind = .number, .start = start, .end = index });
            continue;
        }
        var length: usize = 1;
        if (index + 1 < source.len) {
            const pair = source[index .. index + 2];
            const pairs = [_][]const u8{
                "->", "=>", "==", "!=", "<=", ">=", "&&", "||", "::",
                "+=", "-=", "*=", "/=", "%=", "..",
            };
            for (pairs) |candidate| {
                if (std.mem.eql(u8, pair, candidate)) {
                    length = 2;
                    break;
                }
            }
        }
        try tokens.append(.{ .kind = .symbol, .start = index, .end = index + length });
        index += length;
    }

    var line: u32 = 1;
    var cursor: usize = 0;
    for (tokens.items) |*token| {
        while (cursor < token.start) : (cursor += 1) {
            if (source[cursor] == '\n') line += 1;
        }
        token.line = line;
    }
    return tokens.toOwnedSlice();
}

fn isKeywordText(name: []const u8) bool {
    const keywords = [_][]const u8{
        "fn",     "let",      "var",    "mut",    "if",         "else",   "while",  "for",   "in",     "return",
        "break",  "continue", "struct", "enum",   "type",       "impl",   "extern", "pub",   "unsafe", "const",
        "import", "match",    "as",     "true",   "false",      "nil",    "and",    "or",    "not",    "is",
        "on",     "state",    "entry",  "always", "transition", "export", "self",   "defer", "loop",   "switch",
    };
    for (keywords) |keyword| {
        if (std.mem.eql(u8, name, keyword)) return true;
    }
    return false;
}

fn isBuiltinText(name: []const u8) bool {
    const builtins = [_][]const u8{
        "print",            "free",          "malloc",        "ptr_load",     "ptr_store",
        "reinterpret_cast", "addr",          "sizeof",        "alignof",      "print_i64",
        "print_f64",        "print_str",     "read_i64",      "bplus_exit",   "bplus_malloc",
        "bplus_free",       "bpc_read_line", "bpc_str_equal", "GetStdHandle", "WriteConsoleA",
        "ReadConsoleA",     "ExitProcess",   "GetLastError",  "VirtualAlloc", "LoadLibraryA",
        "GetProcAddress",
    };
    for (builtins) |builtin| {
        if (std.mem.eql(u8, name, builtin)) return true;
    }
    return false;
}

fn isTypeNameText(name: []const u8) bool {
    const types = [_][]const u8{
        "i8",   "i16",   "i32",   "i64", "i128", "u8",   "u16",    "u32",    "u64",
        "u128", "isize", "usize", "f32", "f64",  "bool", "string", "String", "str",
        "void", "char",  "byte",
    };
    for (types) |type_name| {
        if (std.mem.eql(u8, name, type_name)) return true;
    }
    return false;
}

const FuncSig = struct {
    name: []const u8,
    params: usize,
    name_offset: usize,
    params_start: usize,
    params_end: usize,
    body_start: usize,
    body_end: usize,
    has_body: bool,
};

const Local = struct {
    name: []const u8,
    name_offset: usize,
    type_name: ?[]const u8 = null,
    decl_index: usize,
    mutable: bool,
    assigned: bool,
    initialized: bool,
    used: bool,
    mut_offset: usize,
    explicit: bool,
};

fn analyzeTokens(self: *Checker) !void {
    const tokens = try tokenize(self.allocator, self.source);
    defer self.allocator.free(tokens);

    var funcs = std.StringHashMap(FuncSig).init(self.allocator);
    defer funcs.deinit();
    var types = std.StringHashMap(void).init(self.allocator);
    defer types.deinit();
    var globals = std.StringHashMap(void).init(self.allocator);
    defer globals.deinit();

    try collectTopLevel(self, tokens, &funcs, &types, &globals);

    var iterator = funcs.iterator();
    while (iterator.next()) |entry| {
        const signature = entry.value_ptr.*;
        if (!signature.has_body) continue;
        try analyzeFunctionBody(self, tokens, signature, &funcs, &types, &globals);
    }
}

fn collectTopLevel(
    self: *Checker,
    tokens: []const Tok,
    funcs: *std.StringHashMap(FuncSig),
    types: *std.StringHashMap(void),
    globals: *std.StringHashMap(void),
) !void {
    var index: usize = 0;
    var depth: i32 = 0;
    while (index < tokens.len) : (index += 1) {
        const token = tokens[index];
        if (token.kind == .symbol) {
            if (isSymbolText(self.source, token, "{")) depth += 1;
            if (isSymbolText(self.source, token, "}")) depth -= 1;
            continue;
        }
        if (token.kind != .ident) continue;
        const text = tokText(self.source, token);

        if (std.mem.eql(u8, text, "var") or std.mem.eql(u8, text, "let")) {
            var cursor = index + 1;
            if (cursor < tokens.len and tokens[cursor].kind == .ident and
                std.mem.eql(u8, tokText(self.source, tokens[cursor]), "mut"))
            {
                cursor += 1;
            }
            if (cursor < tokens.len and tokens[cursor].kind == .ident) {
                globals.put(tokText(self.source, tokens[cursor]), {}) catch {};
            }
            continue;
        }
        if (depth != 0) continue;

        if (std.mem.eql(u8, text, "extern")) {
            if (index + 1 < tokens.len and tokens[index + 1].kind == .ident and
                std.mem.eql(u8, tokText(self.source, tokens[index + 1]), "fn"))
            {
                index = try parseFnSignature(self, tokens, index + 1, funcs) - 1;
            }
            continue;
        }
        if (std.mem.eql(u8, text, "fn")) {
            index = try parseFnSignature(self, tokens, index, funcs) - 1;
            continue;
        }
        if (std.mem.eql(u8, text, "struct") or std.mem.eql(u8, text, "enum") or
            std.mem.eql(u8, text, "type") or std.mem.eql(u8, text, "impl"))
        {
            if (index + 1 < tokens.len and tokens[index + 1].kind == .ident) {
                types.put(tokText(self.source, tokens[index + 1]), {}) catch {};
            }
            var scan = index + 2;
            while (scan < tokens.len and !isSymbolText(self.source, tokens[scan], "{")) : (scan += 1) {}
            if (scan < tokens.len) {
                var nesting: i32 = 0;
                while (scan < tokens.len) : (scan += 1) {
                    if (isSymbolText(self.source, tokens[scan], "{")) nesting += 1;
                    if (isSymbolText(self.source, tokens[scan], "}")) {
                        nesting -= 1;
                        if (nesting == 0) {
                            scan += 1;
                            break;
                        }
                    }
                }
                index = scan - 1;
            }
            continue;
        }
        if (std.mem.eql(u8, text, "const")) {
            if (index + 1 < tokens.len and tokens[index + 1].kind == .ident) {
                globals.put(tokText(self.source, tokens[index + 1]), {}) catch {};
            }
        }
    }
}

fn parseFnSignature(
    self: *Checker,
    tokens: []const Tok,
    fn_index: usize,
    funcs: *std.StringHashMap(FuncSig),
) !usize {
    var index = fn_index + 1;
    if (index >= tokens.len or tokens[index].kind != .ident) return fn_index + 1;
    const name_token = tokens[index];
    const name = tokText(self.source, name_token);
    index += 1;
    if (index >= tokens.len or !isSymbolText(self.source, tokens[index], "(")) return index;

    const params_start = index;
    var param_count: usize = 0;
    var nesting: i32 = 0;
    var has_content = false;
    var scan = index;
    var params_end = index;
    while (scan < tokens.len) : (scan += 1) {
        if (isSymbolText(self.source, tokens[scan], "(")) {
            nesting += 1;
            continue;
        }
        if (isSymbolText(self.source, tokens[scan], ")")) {
            nesting -= 1;
            if (nesting == 0) {
                if (has_content) param_count += 1;
                params_end = scan;
                break;
            }
            continue;
        }
        if (nesting == 1 and isSymbolText(self.source, tokens[scan], ",")) {
            param_count += 1;
            has_content = false;
            continue;
        }
        if (nesting == 1) has_content = true;
    }

    const after = params_end + 1;
    var brace = after;
    while (brace < tokens.len) : (brace += 1) {
        if (isSymbolText(self.source, tokens[brace], "{")) break;
        if (isSymbolText(self.source, tokens[brace], ";")) break;
    }
    const has_body = brace < tokens.len and isSymbolText(self.source, tokens[brace], "{");

    var body_start: usize = 0;
    var body_end: usize = 0;
    var next_index = brace;
    if (has_body) {
        body_start = brace + 1;
        var nesting_body: i32 = 0;
        var walk = brace;
        while (walk < tokens.len) : (walk += 1) {
            if (isSymbolText(self.source, tokens[walk], "{")) nesting_body += 1;
            if (isSymbolText(self.source, tokens[walk], "}")) {
                nesting_body -= 1;
                if (nesting_body == 0) {
                    body_end = walk;
                    next_index = walk + 1;
                    break;
                }
            }
        }
    }

    if (funcs.getPtr(name)) |previous| {
        const message = try std.fmt.allocPrint(self.allocator, "function '{s}' is already declared", .{name});
        const related_items = try self.allocator.alloc(Related, 1);
        related_items[0] = .{
            .file = self.file,
            .span = self.spanAt(previous.name_offset, previous.name_offset + name.len),
            .message = "previous declaration is here",
        };
        self.push(.{
            .id = 107,
            .severity = .@"error",
            .stage = .sema,
            .message = message,
            .file = self.file,
            .span = self.spanAt(name_token.start, name_token.end),
            .help = "remove the duplicate or rename one of the functions",
            .related = related_items,
        });
    } else {
        funcs.put(name, .{
            .name = name,
            .params = param_count,
            .name_offset = name_token.start,
            .params_start = params_start,
            .params_end = params_end,
            .body_start = body_start,
            .body_end = body_end,
            .has_body = has_body,
        }) catch {};
    }

    return next_index;
}

fn analyzeFunctionBody(
    self: *Checker,
    tokens: []const Tok,
    signature: FuncSig,
    funcs: *std.StringHashMap(FuncSig),
    types: *std.StringHashMap(void),
    globals: *std.StringHashMap(void),
) !void {
    var locals = std.StringHashMap(Local).init(self.allocator);
    defer locals.deinit();

    var param_index = signature.params_start + 1;
    while (param_index < signature.params_end) {
        var end = param_index;
        var nesting: i32 = 0;
        while (end < signature.params_end) : (end += 1) {
            if (isSymbolText(self.source, tokens[end], "(") or isSymbolText(self.source, tokens[end], "[")) nesting += 1;
            if (isSymbolText(self.source, tokens[end], ")") or isSymbolText(self.source, tokens[end], "]")) nesting -= 1;
            if (nesting == 0 and isSymbolText(self.source, tokens[end], ",")) break;
        }
        var cursor = param_index;
        if (cursor < end and tokens[cursor].kind == .ident and
            std.mem.eql(u8, tokText(self.source, tokens[cursor]), "mut"))
        {
            cursor += 1;
        }
        if (cursor < end and tokens[cursor].kind == .ident) {
            const name_token = tokens[cursor];
            const name = tokText(self.source, name_token);
            var type_name: ?[]const u8 = null;
            if (cursor + 2 < end and isSymbolText(self.source, tokens[cursor + 1], ":") and
                tokens[cursor + 2].kind == .ident)
            {
                type_name = tokText(self.source, tokens[cursor + 2]);
            }
            locals.put(name, .{
                .name = name,
                .name_offset = name_token.start,
                .type_name = type_name,
                .decl_index = cursor,
                .mutable = true,
                .assigned = true,
                .initialized = true,
                .used = false,
                .mut_offset = 0,
                .explicit = false,
            }) catch {};
        }
        param_index = end + 1;
    }

    var loop_stack = std.ArrayList(bool).init(self.allocator);
    defer loop_stack.deinit();
    var loop_depth: usize = 0;
    var pending_loop = false;

    var index = signature.body_start;
    while (index < signature.body_end) : (index += 1) {
        const token = tokens[index];
        if (token.kind == .symbol) {
            if (isSymbolText(self.source, token, "{")) {
                const is_loop = pending_loop;
                pending_loop = false;
                try loop_stack.append(is_loop);
                if (is_loop) loop_depth += 1;
                continue;
            }
            if (isSymbolText(self.source, token, "}")) {
                if (loop_stack.pop()) |is_loop| {
                    if (is_loop and loop_depth > 0) loop_depth -= 1;
                }
                continue;
            }
            continue;
        }
        if (token.kind != .ident) continue;
        const text = tokText(self.source, token);

        if (std.mem.eql(u8, text, "while")) {
            pending_loop = true;
            continue;
        }
        if (std.mem.eql(u8, text, "for")) {
            pending_loop = true;
            var cursor = index + 1;
            if (cursor < signature.body_end and tokens[cursor].kind == .ident and
                std.mem.eql(u8, tokText(self.source, tokens[cursor]), "mut"))
            {
                cursor += 1;
            }
            if (cursor < signature.body_end and tokens[cursor].kind == .ident) {
                const name_token = tokens[cursor];
                const name = tokText(self.source, name_token);
                if (!locals.contains(name)) {
                    locals.put(name, .{
                        .name = name,
                        .name_offset = name_token.start,
                        .decl_index = cursor,
                        .mutable = true,
                        .assigned = true,
                        .initialized = true,
                        .used = false,
                        .mut_offset = 0,
                        .explicit = false,
                    }) catch {};
                }
                index = cursor;
            }
            continue;
        }
        if (std.mem.eql(u8, text, "let") or std.mem.eql(u8, text, "var")) {
            const is_var = std.mem.eql(u8, text, "var");
            var cursor = index + 1;
            var mutable = is_var;
            var mut_offset: usize = 0;
            if (!is_var and cursor < signature.body_end and tokens[cursor].kind == .ident and
                std.mem.eql(u8, tokText(self.source, tokens[cursor]), "mut"))
            {
                mutable = true;
                mut_offset = tokens[cursor].start;
                cursor += 1;
            }
            if (cursor < signature.body_end and tokens[cursor].kind == .ident) {
                const name_token = tokens[cursor];
                const name = tokText(self.source, name_token);
                var type_name: ?[]const u8 = null;
                var has_initializer = false;
                var scan = cursor + 1;
                while (scan < signature.body_end) : (scan += 1) {
                    const scan_token = tokens[scan];
                    if (isSymbolText(self.source, scan_token, ";")) break;
                    if (scan_token.line > name_token.line) break;
                    if (isSymbolText(self.source, scan_token, "=")) {
                        has_initializer = true;
                        break;
                    }
                }
                if (cursor + 1 < signature.body_end and isSymbolText(self.source, tokens[cursor + 1], ":") and
                    cursor + 2 < signature.body_end and tokens[cursor + 2].kind == .ident)
                {
                    type_name = tokText(self.source, tokens[cursor + 2]);
                }
                var zero_initialized = false;
                if (cursor + 1 < signature.body_end and isSymbolText(self.source, tokens[cursor + 1], ":") and
                    cursor + 2 < signature.body_end and isSymbolText(self.source, tokens[cursor + 2], "["))
                {
                    zero_initialized = true;
                }
                if (type_name) |tn| {
                    if (types.contains(tn)) zero_initialized = true;
                }
                if (!locals.contains(name)) {
                    locals.put(name, .{
                        .name = name,
                        .name_offset = name_token.start,
                        .type_name = type_name,
                        .decl_index = cursor,
                        .mutable = mutable,
                        .assigned = false,
                        .initialized = has_initializer or zero_initialized,
                        .used = false,
                        .mut_offset = mut_offset,
                        .explicit = !is_var,
                    }) catch {};
                }
                index = cursor;
            }
            continue;
        }
        if (std.mem.eql(u8, text, "return") or std.mem.eql(u8, text, "break") or
            std.mem.eql(u8, text, "continue"))
        {
            if (!std.mem.eql(u8, text, "return") and loop_depth == 0) {
                const message = try std.fmt.allocPrint(self.allocator, "'{s}' outside of a loop", .{text});
                self.push(.{
                    .id = 403,
                    .severity = .@"error",
                    .stage = .sema,
                    .message = message,
                    .file = self.file,
                    .span = self.spanAt(token.start, token.end),
                    .help = "move it inside a while or for loop",
                });
            }
            try reportUnreachable(self, tokens, index, signature.body_end, text);
            continue;
        }

        const previous = if (index > signature.body_start) tokText(self.source, tokens[index - 1]) else "";
        const next = if (index + 1 < signature.body_end) tokText(self.source, tokens[index + 1]) else "";
        if (std.mem.eql(u8, previous, ".") or std.mem.eql(u8, previous, "::")) continue;
        if (std.mem.eql(u8, next, ":")) continue;
        if (std.mem.eql(u8, next, "=>")) continue;

        if (locals.getPtr(text)) |local| {
            if (local.decl_index == index) continue;
            if (local.decl_index > index) {
                const message = try std.fmt.allocPrint(self.allocator, "'{s}' is used before its declaration", .{text});
                self.push(.{
                    .id = 106,
                    .severity = .@"error",
                    .stage = .sema,
                    .message = message,
                    .file = self.file,
                    .span = self.spanAt(token.start, token.end),
                    .help = "move the declaration above the first use",
                });
                continue;
            }
            local.used = true;
            const simple_assign = std.mem.eql(u8, next, "=");
            const compound_assign = std.mem.eql(u8, next, "+=") or std.mem.eql(u8, next, "-=") or
                std.mem.eql(u8, next, "*=") or std.mem.eql(u8, next, "/=") or
                std.mem.eql(u8, next, "%=");
            if (simple_assign or compound_assign) local.assigned = true;
            if (std.mem.eql(u8, previous, "mut") and index >= signature.body_start + 2 and
                isSymbolText(self.source, tokens[index - 2], "&"))
            {
                local.assigned = true;
                local.initialized = true;
            }
            if (simple_assign) {
                local.initialized = true;
            } else if (!local.initialized) {
                const message = try std.fmt.allocPrint(
                    self.allocator,
                    "variable '{s}' is used before being initialized",
                    .{text},
                );
                self.push(.{
                    .id = 211,
                    .severity = .@"error",
                    .stage = .sema,
                    .message = message,
                    .file = self.file,
                    .span = self.spanAt(token.start, token.end),
                    .help = "initialize the variable before reading it",
                });
            } else if (compound_assign) {
                local.initialized = true;
            }
            continue;
        }

        if (isKeywordText(text)) continue;
        if (isTypeNameText(text) or types.contains(text)) continue;
        if (text.len > 0 and text[0] >= 'A' and text[0] <= 'Z') continue;
        if (globals.contains(text)) continue;
        if (funcs.get(text)) |callee| {
            if (std.mem.eql(u8, next, "(")) try checkArity(self, tokens, index, callee, signature.body_end);
            continue;
        }
        if (isBuiltinText(text)) continue;

        if (std.mem.eql(u8, next, "(")) {
            const message = try std.fmt.allocPrint(self.allocator, "unknown function '{s}'", .{text});
            self.push(.{
                .id = 103,
                .severity = .@"error",
                .stage = .sema,
                .message = message,
                .file = self.file,
                .span = self.spanAt(token.start, token.end),
                .help = "declare the function, import it, or fix the spelling",
            });
        } else {
            const message = try std.fmt.allocPrint(self.allocator, "cannot find '{s}' in this scope", .{text});
            self.push(.{
                .id = 101,
                .severity = .@"error",
                .stage = .sema,
                .message = message,
                .file = self.file,
                .span = self.spanAt(token.start, token.end),
                .help = "declare the name or fix the spelling",
            });
        }
    }

    var iterator = locals.iterator();
    while (iterator.next()) |entry| {
        const local = entry.value_ptr.*;
        if (!local.explicit or !local.mutable or local.assigned or !local.used) continue;
        const message = try std.fmt.allocPrint(
            self.allocator,
            "binding '{s}' is declared mutable but never reassigned",
            .{local.name},
        );
        const edits = try self.allocator.alloc(Edit, 1);
        edits[0] = .{ .start = local.mut_offset, .end = local.name_offset, .text = "" };
        const fixes = try self.allocator.alloc(Fix, 1);
        fixes[0] = .{ .title = "remove 'mut'", .safety = .safe, .edits = edits };
        self.push(.{
            .id = 312,
            .severity = .@"error",
            .stage = .sema,
            .message = message,
            .file = self.file,
            .span = self.spanAt(local.mut_offset, local.name_offset),
            .help = "remove 'mut' or reassign the binding somewhere",
            .fixes = fixes,
        });
    }
}

fn checkArity(
    self: *Checker,
    tokens: []const Tok,
    name_index: usize,
    callee: FuncSig,
    limit: usize,
) !void {
    var index = name_index + 1;
    if (index >= limit or !isSymbolText(self.source, tokens[index], "(")) return;
    var nesting: i32 = 0;
    var count: usize = 0;
    var has_content = false;
    while (index < limit) : (index += 1) {
        if (isSymbolText(self.source, tokens[index], "(")) {
            nesting += 1;
            continue;
        }
        if (isSymbolText(self.source, tokens[index], ")")) {
            nesting -= 1;
            if (nesting == 0) {
                if (has_content) count += 1;
                break;
            }
            continue;
        }
        if (nesting == 1 and isSymbolText(self.source, tokens[index], ",")) {
            count += 1;
            has_content = false;
            continue;
        }
        if (nesting == 1) has_content = true;
    }
    if (count == callee.params) return;

    const message = try std.fmt.allocPrint(
        self.allocator,
        "function '{s}' expects {d} argument(s), found {d}",
        .{ callee.name, callee.params, count },
    );
    const expected = try std.fmt.allocPrint(self.allocator, "{d}", .{callee.params});
    const found = try std.fmt.allocPrint(self.allocator, "{d}", .{count});
    const name_token = tokens[name_index];
    self.push(.{
        .id = 209,
        .severity = .@"error",
        .stage = .type,
        .message = message,
        .file = self.file,
        .span = self.spanAt(name_token.start, name_token.end),
        .expected = expected,
        .found = found,
        .help = "pass exactly the declared number of arguments",
    });
}

fn reportUnreachable(self: *Checker, tokens: []const Tok, keyword_index: usize, limit: usize, keyword: []const u8) !void {
    var index = keyword_index + 1;
    var nesting: i32 = 0;
    var previous = keyword_index;
    while (index < limit) : (index += 1) {
        const token = tokens[index];
        if (isSymbolText(self.source, token, "(") or
            isSymbolText(self.source, token, "[") or
            isSymbolText(self.source, token, "{"))
        {
            nesting += 1;
            previous = index;
            continue;
        }
        if (isSymbolText(self.source, token, ")") or
            isSymbolText(self.source, token, "]") or
            isSymbolText(self.source, token, "}"))
        {
            if (nesting == 0) return;
            nesting -= 1;
            previous = index;
            continue;
        }
        if (nesting == 0 and isSymbolText(self.source, token, ";")) {
            previous = index;
            break;
        }
        if (nesting == 0 and token.line > tokens[previous].line and
            !continuesExpression(self.source, tokens[previous]))
        {
            break;
        }
        previous = index;
    }
    if (index >= limit) return;
    if (isSymbolText(self.source, tokens[index], ";")) index += 1;
    if (index >= limit) return;
    if (isSymbolText(self.source, tokens[index], "}")) return;
    const message = try std.fmt.allocPrint(self.allocator, "unreachable code after '{s}'", .{keyword});
    self.push(.{
        .id = 108,
        .severity = .@"error",
        .stage = .sema,
        .message = message,
        .file = self.file,
        .span = self.spanAt(tokens[index].start, tokens[index].end),
        .help = "remove the unreachable statement or change the control flow",
    });
}

fn continuesExpression(source: []const u8, token: Tok) bool {
    const text = tokText(source, token);
    const markers = [_][]const u8{
        "+",  "-",  "*",   "/",  "%",   ",", "=", "==", "!=", "<",  ">",  "<=", ">=",
        "&&", "||", "and", "or", "not", ".", "(", "[",  "{",  "->", "=>", "::", "!",
    };
    for (markers) |marker| {
        if (std.mem.eql(u8, text, marker)) return true;
    }
    return false;
}

pub fn fingerprintOf(diagnostic: Diagnostic) [16]u8 {
    var hasher = std.crypto.hash.sha2.Sha256.init(.{});
    var id_buffer: [24]u8 = undefined;
    const id_text = std.fmt.bufPrint(&id_buffer, "{d}", .{diagnostic.id}) catch "";
    hasher.update(id_text);
    hasher.update("|");
    hasher.update(diagnostic.file);
    hasher.update("|");
    hasher.update(diagnostic.message);
    var digest: [32]u8 = undefined;
    hasher.final(&digest);
    var output: [16]u8 = undefined;
    const hex = "0123456789abcdef";
    for (0..8) |i| {
        output[i * 2] = hex[digest[i] >> 4];
        output[i * 2 + 1] = hex[digest[i] & 0x0f];
    }
    return output;
}

pub const AppliedFixes = struct {
    source: []u8,
    applied: usize,
    skipped: usize,
};

pub fn applySafeFixes(
    allocator: std.mem.Allocator,
    source: []const u8,
    diagnostics: []const Diagnostic,
    include_suggested: bool,
) !AppliedFixes {
    var accepted = std.ArrayList(Edit).init(allocator);
    defer accepted.deinit();
    var applied: usize = 0;
    var skipped: usize = 0;

    for (diagnostics) |diagnostic| {
        for (diagnostic.fixes) |fix| {
            if (fix.safety == .suggested and !include_suggested) {
                skipped += 1;
                continue;
            }
            var usable = true;
            for (fix.edits) |edit| {
                if (edit.start > edit.end or edit.end > source.len) {
                    usable = false;
                    break;
                }
                for (accepted.items) |taken| {
                    const overlaps = edit.start < taken.end and taken.start < edit.end;
                    if (overlaps) {
                        usable = false;
                        break;
                    }
                }
                if (!usable) break;
            }
            if (!usable) {
                skipped += 1;
                continue;
            }
            try accepted.appendSlice(fix.edits);
            applied += 1;
        }
    }

    std.sort.insertion(Edit, accepted.items, {}, lessThanEdit);
    var output = std.ArrayList(u8).init(allocator);
    errdefer output.deinit();
    var cursor: usize = 0;
    for (accepted.items) |edit| {
        if (edit.start > cursor) try output.appendSlice(source[cursor..edit.start]);
        try output.appendSlice(edit.text);
        cursor = edit.end;
    }
    if (cursor < source.len) try output.appendSlice(source[cursor..]);
    return .{ .source = try output.toOwnedSlice(), .applied = applied, .skipped = skipped };
}

fn lessThanEdit(_: void, left: Edit, right: Edit) bool {
    if (left.start != right.start) return left.start < right.start;
    return left.end < right.end;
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
    suppressed: usize,
) !void {
    try writer.writeAll("{\"schema\":\"bpc.meta/1\",\"version\":\"0.1.0\",\"target\":");
    try writeJsonString(writer, target);
    try writer.writeAll(",\"file\":");
    try writeJsonString(writer, file);
    try writer.print(",\"max_errors\":{d},\"suppressed\":{d}}}\n", .{ max_errors, suppressed });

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
    suppressed: usize,
) !void {
    try writer.writeAll("{\"schema\":\"bpc.report/1\",\"meta\":{\"schema\":\"bpc.meta/1\",\"version\":\"0.1.0\",\"target\":");
    try writeJsonString(writer, target);
    try writer.writeAll(",\"file\":");
    try writeJsonString(writer, file);
    try writer.print(",\"max_errors\":{d},\"suppressed\":{d}}},\"diagnostics\":[", .{ max_errors, suppressed });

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
    const fingerprint = fingerprintOf(diagnostic);
    try writer.writeAll(",\"fingerprint\":\"");
    try writer.writeAll(&fingerprint);
    try writer.writeByte('"');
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
        101 => "AGENTS/ERROR_CODES.md#E0101",
        102 => "AGENTS/ERROR_CODES.md#E0102",
        103 => "AGENTS/ERROR_CODES.md#E0103",
        105 => "AGENTS/ERROR_CODES.md#E0105",
        106 => "AGENTS/ERROR_CODES.md#E0106",
        107 => "AGENTS/ERROR_CODES.md#E0107",
        108 => "AGENTS/ERROR_CODES.md#E0108",
        203 => "AGENTS/ERROR_CODES.md#E0203",
        205 => "AGENTS/ERROR_CODES.md#E0205",
        207 => "AGENTS/ERROR_CODES.md#E0207",
        208 => "AGENTS/ERROR_CODES.md#E0208",
        209 => "AGENTS/ERROR_CODES.md#E0209",
        211 => "AGENTS/ERROR_CODES.md#E0211",
        306 => "AGENTS/ERROR_CODES.md#E0306",
        309 => "AGENTS/ERROR_CODES.md#E0309",
        311 => "AGENTS/ERROR_CODES.md#E0311",
        312 => "AGENTS/ERROR_CODES.md#E0312",
        403 => "AGENTS/ERROR_CODES.md#E0403",
        else => "AGENTS/ERROR_CODES.md",
    };
}

pub fn writeJsonString(writer: anytype, value: []const u8) !void {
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
