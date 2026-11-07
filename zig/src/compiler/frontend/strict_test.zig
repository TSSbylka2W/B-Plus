const std = @import("std");
const strict = @import("strict.zig");

fn run(arena: *std.heap.ArenaAllocator, source: []const u8) ![]strict.Diagnostic {
    const diagnostics = try strict.checkSource(arena.allocator(), source, "test.b+");
    strict.sortDiagnostics(diagnostics);
    return diagnostics;
}

fn countId(diagnostics: []const strict.Diagnostic, id: u32) usize {
    var total: usize = 0;
    for (diagnostics) |diagnostic| {
        if (diagnostic.id == id) total += 1;
    }
    return total;
}

test "condition must be bool" {
    var arena = std.heap.ArenaAllocator.init(std.testing.allocator);
    defer arena.deinit();
    const source =
        \\fn f(n: i64) {
        \\    if n {
        \\    }
        \\}
        \\
    ;
    const diagnostics = try run(&arena, source);
    try std.testing.expectEqual(@as(usize, 1), diagnostics.len);
    try std.testing.expectEqual(@as(u32, 205), diagnostics[0].id);
    try std.testing.expectEqual(@as(u32, 2), diagnostics[0].span.line);
}

test "bool variable is a valid condition" {
    var arena = std.heap.ArenaAllocator.init(std.testing.allocator);
    defer arena.deinit();
    const source =
        \\fn f() {
        \\    let flag: bool = true
        \\    if flag {
        \\    }
        \\}
        \\
    ;
    const diagnostics = try run(&arena, source);
    try std.testing.expectEqual(@as(usize, 0), diagnostics.len);
}

test "duplicate declaration is reported with related span" {
    var arena = std.heap.ArenaAllocator.init(std.testing.allocator);
    defer arena.deinit();
    const source =
        \\fn f() {
        \\    let x = 1
        \\    let x = 2
        \\    print_i64(x)
        \\}
        \\
    ;
    const diagnostics = try run(&arena, source);
    try std.testing.expectEqual(@as(usize, 1), diagnostics.len);
    try std.testing.expectEqual(@as(u32, 102), diagnostics[0].id);
    try std.testing.expectEqual(@as(usize, 1), diagnostics[0].related.len);
}

test "assignment to immutable offers a safe fix" {
    var arena = std.heap.ArenaAllocator.init(std.testing.allocator);
    defer arena.deinit();
    const source =
        \\fn f() {
        \\    let x = 1
        \\    x = 2
        \\    print_i64(x)
        \\}
        \\
    ;
    const diagnostics = try run(&arena, source);
    try std.testing.expectEqual(@as(usize, 1), diagnostics.len);
    try std.testing.expectEqual(@as(u32, 306), diagnostics[0].id);
    try std.testing.expectEqual(@as(usize, 1), diagnostics[0].fixes.len);
    try std.testing.expectEqual(strict.Safety.safe, diagnostics[0].fixes[0].safety);
    try std.testing.expectEqualStrings("mut ", diagnostics[0].fixes[0].edits[0].text);
}

test "unused variable is an error" {
    var arena = std.heap.ArenaAllocator.init(std.testing.allocator);
    defer arena.deinit();
    const source =
        \\fn f() {
        \\    let value = 1
        \\}
        \\
    ;
    const diagnostics = try run(&arena, source);
    try std.testing.expectEqual(@as(usize, 1), diagnostics.len);
    try std.testing.expectEqual(@as(u32, 105), diagnostics[0].id);
    try std.testing.expectEqual(strict.Severity.@"error", diagnostics[0].severity);
}

test "missing return uses a real byte span" {
    var arena = std.heap.ArenaAllocator.init(std.testing.allocator);
    defer arena.deinit();
    const source =
        \\fn f() -> i64 {
        \\    let x = 1
        \\    print_i64(x)
        \\}
        \\
    ;
    const diagnostics = try run(&arena, source);
    try std.testing.expectEqual(@as(usize, 1), diagnostics.len);
    try std.testing.expectEqual(@as(u32, 203), diagnostics[0].id);
    try std.testing.expect(diagnostics[0].span.start > 0);
    try std.testing.expect(diagnostics[0].span.start < source.len);
}

test "implicit conversion is rejected" {
    var arena = std.heap.ArenaAllocator.init(std.testing.allocator);
    defer arena.deinit();
    const source =
        \\fn f() {
        \\    let x: i64 = "text"
        \\    print_i64(x)
        \\}
        \\
    ;
    const diagnostics = try run(&arena, source);
    try std.testing.expectEqual(@as(usize, 1), diagnostics.len);
    try std.testing.expectEqual(@as(u32, 207), diagnostics[0].id);
    try std.testing.expectEqualStrings("string", diagnostics[0].found.?);
}

test "integer literal range is checked" {
    var arena = std.heap.ArenaAllocator.init(std.testing.allocator);
    defer arena.deinit();
    const source =
        \\fn f() {
        \\    let x: i8 = 300
        \\    print_i64(x)
        \\}
        \\
    ;
    const diagnostics = try run(&arena, source);
    try std.testing.expectEqual(@as(usize, 1), diagnostics.len);
    try std.testing.expectEqual(@as(u32, 208), diagnostics[0].id);
}

test "division by zero is rejected" {
    var arena = std.heap.ArenaAllocator.init(std.testing.allocator);
    defer arena.deinit();
    const source =
        \\fn f(n: i64) -> i64 {
        \\    return n / 0
        \\}
        \\
    ;
    const diagnostics = try run(&arena, source);
    try std.testing.expectEqual(@as(usize, 1), diagnostics.len);
    try std.testing.expectEqual(@as(u32, 309), diagnostics[0].id);
}

test "self assignment is rejected" {
    var arena = std.heap.ArenaAllocator.init(std.testing.allocator);
    defer arena.deinit();
    const source =
        \\fn f() {
        \\    let mut x = 1
        \\    x = x
        \\    print_i64(x)
        \\}
        \\
    ;
    const diagnostics = try run(&arena, source);
    try std.testing.expectEqual(@as(usize, 1), diagnostics.len);
    try std.testing.expectEqual(@as(u32, 311), diagnostics[0].id);
}

test "type error does not cascade into unused warning" {
    var arena = std.heap.ArenaAllocator.init(std.testing.allocator);
    defer arena.deinit();
    const source =
        \\fn f() {
        \\    let x: i8 = 300
        \\}
        \\
    ;
    const diagnostics = try run(&arena, source);
    try std.testing.expectEqual(@as(usize, 1), diagnostics.len);
    try std.testing.expectEqual(@as(u32, 208), diagnostics[0].id);
    try std.testing.expectEqual(@as(usize, 0), countId(diagnostics, 105));
}

test "diagnostics are deterministic and sorted" {
    var arena = std.heap.ArenaAllocator.init(std.testing.allocator);
    defer arena.deinit();
    const source =
        \\fn f(n: i64) {
        \\    let x = 1
        \\    x = 2
        \\    let unused = 3
        \\    if n {
        \\    }
        \\}
        \\
    ;
    const first = try run(&arena, source);
    const second = try run(&arena, source);
    try std.testing.expectEqual(first.len, second.len);
    for (first, second) |left, right| {
        try std.testing.expectEqual(left.id, right.id);
        try std.testing.expectEqual(left.span.start, right.span.start);
        try std.testing.expectEqual(left.span.end, right.span.end);
    }
    var previous: usize = 0;
    for (first) |diagnostic| {
        try std.testing.expect(diagnostic.span.start >= previous);
        previous = diagnostic.span.start;
    }
}
