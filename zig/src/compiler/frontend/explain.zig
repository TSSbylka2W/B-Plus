const std = @import("std");

pub const Entry = struct {
    id: u32,
    title: []const u8,
    stage: []const u8,
    message: []const u8,
    help: []const u8,
    example: []const u8,
};

const entries = [_]Entry{
    .{ .id = 1, .title = "unexpected token", .stage = "parse", .message = "expected {expected}, found {found}", .help = "insert or remove the token described by expected/found", .example = "fn main( {" },
    .{ .id = 2, .title = "unterminated string", .stage = "lex", .message = "unterminated string literal", .help = "close the string with a double quote", .example = "let s = \"abc" },
    .{ .id = 3, .title = "invalid number literal", .stage = "lex", .message = "invalid number literal '{text}'", .help = "remove characters that are not digits, sign, dot or exponent", .example = "let x = 12abc" },
    .{ .id = 4, .title = "invalid escape sequence", .stage = "lex", .message = "unknown escape sequence '\\{ch}'", .help = "use a supported escape: \\n \\r \\t \\\\ \\\" \\0 \\xNN", .example = "let s = \"a\\q\"" },
    .{ .id = 101, .title = "unknown name", .stage = "sema", .message = "cannot find '{name}' in this scope", .help = "declare the name or fix the spelling using expected", .example = "print(missing_name)" },
    .{ .id = 102, .title = "duplicate declaration", .stage = "sema", .message = "'{name}' is already declared", .help = "rename the binding or remove the duplicate", .example = "let x = 1\nlet x = 2" },
    .{ .id = 103, .title = "unknown builtin", .stage = "sema", .message = "'{name}' is not a builtin function", .help = "use one of the builtins listed in expected", .example = "print_int(1)" },
    .{ .id = 104, .title = "unresolved import", .stage = "sema", .message = "cannot resolve import '{path}'", .help = "check the path relative to the project root", .example = "import \"missing.b+\"" },
    .{ .id = 105, .title = "unused variable", .stage = "sema", .message = "unused variable '{name}'", .help = "use the binding or remove the declaration", .example = "let x = 1" },
    .{ .id = 106, .title = "use before declaration", .stage = "sema", .message = "'{name}' is used before its declaration", .help = "move the declaration above the first use", .example = "print(x)\nlet x = 1" },
    .{ .id = 107, .title = "duplicate function", .stage = "sema", .message = "function '{name}' is already declared", .help = "remove the duplicate or rename one of the functions", .example = "fn f() {}\nfn f() {}" },
    .{ .id = 108, .title = "unreachable code", .stage = "sema", .message = "unreachable code after '{keyword}'", .help = "remove the unreachable statement or change the control flow", .example = "return 1\nprint(2)" },
    .{ .id = 201, .title = "type mismatch", .stage = "type", .message = "expected {expected}, found {found}", .help = "add an explicit conversion or replace the value", .example = "let x: i64 = \"text\"" },
    .{ .id = 202, .title = "unknown field", .stage = "type", .message = "no field '{name}' on type '{type}'", .help = "use the closest field listed in expected", .example = "p.missing" },
    .{ .id = 203, .title = "missing return", .stage = "type", .message = "function '{name}' must return '{type}' on all paths", .help = "add a return statement or change the return type", .example = "fn f() -> i64 { }" },
    .{ .id = 204, .title = "not callable", .stage = "type", .message = "'{type}' is not callable", .help = "remove the call or call a function value", .example = "let x = 1\nx()" },
    .{ .id = 205, .title = "condition is not bool", .stage = "type", .message = "condition must be bool, found '{type}'", .help = "compare explicitly: 'x != 0', 'x != nil' or use a bool", .example = "if count { }" },
    .{ .id = 206, .title = "missing match arm", .stage = "type", .message = "non-exhaustive match: missing '{variant}'", .help = "add the missing variant or an explicit wildcard", .example = "match x { A => 1 }" },
    .{ .id = 207, .title = "implicit conversion", .stage = "type", .message = "cannot convert '{from}' to '{to}' implicitly", .help = "use an explicit cast or constructor", .example = "let x: i64 = 1.5" },
    .{ .id = 208, .title = "literal out of range", .stage = "type", .message = "literal '{value}' does not fit in '{type}'", .help = "choose a wider type or a smaller literal", .example = "let x: i8 = 300" },
    .{ .id = 209, .title = "wrong argument count", .stage = "type", .message = "function '{name}' expects {expected} argument(s), found {found}", .help = "pass exactly the declared number of arguments", .example = "fn f(a: i64) {}\nf(1, 2)" },
    .{ .id = 211, .title = "use of uninitialized variable", .stage = "sema", .message = "variable '{name}' is used before being initialized", .help = "initialize the variable before reading it", .example = "var x: i64\nprint(x)" },
    .{ .id = 301, .title = "use after move", .stage = "borrow", .message = "'{name}' was moved and cannot be used", .help = "clone the value or pass it by reference", .example = "let b = take(a)\nuse(a)" },
    .{ .id = 302, .title = "mutable borrow conflict", .stage = "borrow", .message = "cannot borrow '{name}' mutably while it is borrowed", .help = "shorten the borrow scope", .example = "let r = &x\nlet m = &mut x" },
    .{ .id = 303, .title = "move out of borrowed value", .stage = "borrow", .message = "cannot move out of borrowed value", .help = "clone the value or keep the borrow", .example = "let b = &buf\nlet c = buf" },
    .{ .id = 304, .title = "missing borrow", .stage = "borrow", .message = "expected reference '{expected}', found '{found}'", .help = "add an ampersand at the call site", .example = "fn f(x: &T)\nf(v)" },
    .{ .id = 305, .title = "reference outlives owner", .stage = "borrow", .message = "reference to '{name}' outlives its owner", .help = "shorten the lifetime or transfer ownership", .example = "return &local" },
    .{ .id = 306, .title = "assign to immutable", .stage = "borrow", .message = "cannot assign to immutable '{name}'", .help = "declare it with 'let mut name'", .example = "let x = 1\nx = 2" },
    .{ .id = 312, .title = "unused mut", .stage = "sema", .message = "binding '{name}' is declared mutable but never reassigned", .help = "remove 'mut' or reassign the binding somewhere", .example = "let mut x = 1\nprint(x)" },
    .{ .id = 401, .title = "lowering failed", .stage = "lower", .message = "cannot lower {what}: {reason}", .help = "simplify the construct named in message", .example = "unsupported expression" },
    .{ .id = 402, .title = "unsupported construct", .stage = "lower", .message = "'{construct}' is not supported yet", .help = "use the workaround described in help", .example = "unsupported construct" },
    .{ .id = 403, .title = "break or continue outside loop", .stage = "sema", .message = "'{keyword}' outside of a loop", .help = "move it inside a while or for loop", .example = "break" },
    .{ .id = 501, .title = "codegen failure", .stage = "codegen", .message = "cannot generate code for {what}", .help = "report a bug when the construct is valid", .example = "invalid IR" },
    .{ .id = 502, .title = "register allocation failure", .stage = "codegen", .message = "register allocation failed: {reason}", .help = "simplify the function or report a bug", .example = "too many live values" },
    .{ .id = 601, .title = "unresolved symbol", .stage = "link", .message = "undefined symbol '{name}'", .help = "declare the function or add a builtin", .example = "missing_symbol" },
    .{ .id = 602, .title = "missing entry", .stage = "link", .message = "entry point '{name}' not found", .help = "check the runtime and the entry name", .example = "bplus_start" },
    .{ .id = 603, .title = "unsupported relocation", .stage = "link", .message = "unsupported relocation {type} for '{symbol}'", .help = "add support to the native linker", .example = "R_X86_64_UNKNOWN" },
    .{ .id = 604, .title = "truncated object", .stage = "link", .message = "{format} object is truncated", .help = "rebuild the object", .example = "truncated COFF" },
    .{ .id = 701, .title = "file not found", .stage = "io", .message = "cannot read '{path}'", .help = "check the path", .example = "missing.b+" },
    .{ .id = 702, .title = "permission denied", .stage = "io", .message = "permission denied: '{path}'", .help = "check file permissions", .example = "locked.b+" },
    .{ .id = 901, .title = "internal invariant violated", .stage = "internal", .message = "internal error: {what}", .help = "report a bug; do not rewrite user code", .example = "invariant failed" },
    .{ .id = 902, .title = "undefined vreg", .stage = "internal", .message = "undefined virtual register in function '{name}'", .help = "report a bug in function return type lowering", .example = "vreg missing" },
    .{ .id = 903, .title = "verifier failure", .stage = "internal", .message = "verifier failed at {stage}: {detail}", .help = "do not disable the verifier; report a bug", .example = "verify failed" },
    .{ .id = 904, .title = "linker invariant", .stage = "internal", .message = "linker invariant violated: {detail}", .help = "report a bug in the native linker", .example = "bad symbol index" },
};

pub fn find(id: u32) ?Entry {
    for (entries) |entry| {
        if (entry.id == id) return entry;
    }
    return null;
}

pub fn all() []const Entry {
    return &entries;
}

pub fn renderHuman(writer: anytype, entry: Entry) !void {
    try writer.print("E{d:0>4}: {s}\n", .{ entry.id, entry.title });
    try writer.print("  stage:   {s}\n", .{entry.stage});
    try writer.print("  message: {s}\n", .{entry.message});
    try writer.print("  help:    {s}\n", .{entry.help});
    try writer.print("  example: {s}\n", .{entry.example});
}

pub fn renderJson(writer: anytype, entry: Entry) !void {
    try writer.print("{{\"schema\":\"bpc.explain/1\",\"id\":\"E{d:0>4}\",\"title\":", .{entry.id});
    try writeJsonString(writer, entry.title);
    try writer.writeAll(",\"stage\":");
    try writeJsonString(writer, entry.stage);
    try writer.writeAll(",\"message\":");
    try writeJsonString(writer, entry.message);
    try writer.writeAll(",\"help\":");
    try writeJsonString(writer, entry.help);
    try writer.writeAll(",\"example\":");
    try writeJsonString(writer, entry.example);
    try writer.print(",\"docs\":\"AGENTS/ERROR_CODES.md#E{d:0>4}\"}}\n", .{entry.id});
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
