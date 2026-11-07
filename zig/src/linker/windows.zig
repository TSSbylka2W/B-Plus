const std = @import("std");
const LinkOptions = @import("linker.zig").LinkOptions;
const LinkMode = @import("linker.zig").LinkMode;

/// Environment variable that points bpc at a specific lld-link.exe.
pub const lld_env = "BPC_LLD";
/// Environment variable that points bpc at a specific zig executable
/// (used as an lld-link fallback: `zig lld-link` / `zig cc`).
pub const zig_env = "BPC_ZIG";

const fallback_paths = [_][]const u8{
    "C:\\Program Files\\LLVM\\bin\\lld-link.exe",
    "C:\\Program Files (x86)\\LLVM\\bin\\lld-link.exe",
};

fn isFile(path: []const u8) bool {
    std.fs.accessAbsolute(path, .{}) catch return false;
    return true;
}

fn findInPath(allocator: std.mem.Allocator, name: []const u8) ?[]const u8 {
    const path_var = std.process.getEnvVarOwned(allocator, "PATH") catch return null;
    var dirs = std.mem.splitScalar(u8, path_var, ';');
    while (dirs.next()) |dir| {
        if (dir.len == 0) continue;
        const candidate = std.fs.path.join(allocator, &.{ dir, name }) catch continue;
        if (isFile(candidate)) return candidate;
    }
    return null;
}

/// Finds lld-link.exe without relying on a hard-coded install path:
///   1. BPC_LLD environment variable
///   2. every directory in PATH
///   3. the default LLVM installation directories
pub fn findLld(allocator: std.mem.Allocator) ?[]const u8 {
    if (std.process.getEnvVarOwned(allocator, lld_env)) |from_env| {
        if (from_env.len > 0 and isFile(from_env)) return from_env;
    } else |_| {}

    if (findInPath(allocator, "lld-link.exe")) |found| return found;

    for (fallback_paths) |candidate| {
        if (isFile(candidate)) return candidate;
    }
    return null;
}

/// Finds a Zig executable that can link Windows binaries (`zig cc` / `zig lld-link`).
/// This makes bpc work with only the pinned Zig toolchain installed.
///   1. BPC_ZIG environment variable
///   2. zig.exe in PATH
///   3. zig in PATH (no extension)
pub fn findZig(allocator: std.mem.Allocator) ?[]const u8 {
    if (std.process.getEnvVarOwned(allocator, zig_env)) |from_env| {
        if (from_env.len > 0 and isFile(from_env)) return from_env;
    } else |_| {}

    if (findInPath(allocator, "zig.exe")) |found| return found;
    if (findInPath(allocator, "zig")) |found| return found;
    return null;
}

/// Returns the exe + extra leading args needed to run an MSVC-compatible linker.
/// Prefers a real lld-link.exe; falls back to `zig lld-link`.
pub const Linker = struct {
    exe: []const u8,
    prefix: []const []const u8,
    kind: enum { lld_link, zig },
};

pub fn resolve(allocator: std.mem.Allocator) ?Linker {
    if (findLld(allocator)) |lld| return .{ .exe = lld, .prefix = &.{}, .kind = .lld_link };
    if (findZig(allocator)) |zig| return .{ .exe = zig, .prefix = &.{"lld-link"}, .kind = .zig };
    return null;
}

fn appendBaseArgs(
    aa: std.mem.Allocator,
    args: *std.ArrayList([]const u8),
    options: LinkOptions,
) !void {
    try args.append(options.obj_path);
    for (options.extra_objs) |obj| try args.append(obj);
    try args.append(try std.fmt.allocPrint(aa, "-out:{s}", .{options.output_path}));
    try args.append(try std.fmt.allocPrint(aa, "-entry:{s}", .{options.entry}));
    try args.append(try std.fmt.allocPrint(aa, "-subsystem:{s}", .{options.subsystem}));
    try args.append("-nologo");
    if (options.mode == .dll) try args.append("-dll");
    for (options.lib_dirs) |dir| {
        try args.append(try std.fmt.allocPrint(aa, "-libpath:{s}", .{dir}));
    }
}

fn runLinker(aa: std.mem.Allocator, argv: []const []const u8) !void {
    const result = try std.process.Child.run(.{
        .allocator = aa,
        .argv = argv,
    });

    if (result.stdout.len > 0) std.debug.print("{s}", .{result.stdout});
    if (result.stderr.len > 0) std.debug.print("{s}", .{result.stderr});
    if (result.term != .Exited or result.term.Exited != 0) {
        return error.LinkFailed;
    }
}

/// `zig lld-link` understands MSVC-style flags, so no translation is needed.
fn linkWithZigLld(allocator: std.mem.Allocator, zig_exe: []const u8, options: LinkOptions) !void {
    var arena = std.heap.ArenaAllocator.init(allocator);
    defer arena.deinit();
    const aa = arena.allocator();

    var args = std.ArrayList([]const u8).init(aa);
    try args.append(zig_exe);
    try args.append("lld-link");
    try appendBaseArgs(aa, &args, options);
    for (options.libs) |lib| try args.append(lib);

    try runLinker(aa, args.items);
}

/// `zig cc` fallback: translates `foo.lib` into `-lfoo` and lets Zig find the
/// MinGW import libraries that ship with the toolchain. No C runtime startup
/// files are linked (bpc emits its own entry point).
fn linkWithZigCc(allocator: std.mem.Allocator, zig_exe: []const u8, options: LinkOptions) !void {
    var arena = std.heap.ArenaAllocator.init(allocator);
    defer arena.deinit();
    const aa = arena.allocator();

    var args = std.ArrayList([]const u8).init(aa);
    try args.append(zig_exe);
    try args.append("cc");
    try args.append("-target");
    try args.append("x86_64-windows-gnu");
    try args.append("-nostartfiles");
    try args.append(try std.fmt.allocPrint(aa, "-Wl,--entry={s}", .{options.entry}));
    try args.append(try std.fmt.allocPrint(aa, "-Wl,--subsystem,{s}", .{options.subsystem}));
    try args.append("-o");
    try args.append(options.output_path);
    if (options.mode == .dll) try args.append("-shared");

    try args.append(options.obj_path);
    for (options.extra_objs) |obj| try args.append(obj);
    for (options.lib_dirs) |dir| {
        try args.append(try std.fmt.allocPrint(aa, "-L{s}", .{dir}));
    }
    for (options.libs) |lib| {
        const stem = if (std.mem.endsWith(u8, lib, ".lib"))
            lib[0 .. lib.len - 4]
        else if (std.mem.endsWith(u8, lib, ".a"))
            lib[0 .. lib.len - 2]
        else
            lib;
        try args.append(try std.fmt.allocPrint(aa, "-l{s}", .{stem}));
    }

    try runLinker(aa, args.items);
}

pub fn linkWithLld(allocator: std.mem.Allocator, options: LinkOptions) !void {
    const linker = resolve(allocator) orelse {
        std.debug.print(
            "error: no linker found.\n" ++
                "  Install LLVM (lld-link.exe) and/or Zig, then either add it to PATH or set:\n" ++
                "    {s}=C:\\path\\to\\lld-link.exe\n" ++
                "    {s}=C:\\path\\to\\zig.exe\n",
            .{ lld_env, zig_env },
        );
        return error.LldNotFound;
    };

    switch (linker.kind) {
        .lld_link => {
            var arena = std.heap.ArenaAllocator.init(allocator);
            defer arena.deinit();
            const aa = arena.allocator();

            var args = std.ArrayList([]const u8).init(aa);
            try args.append(linker.exe);
            try appendBaseArgs(aa, &args, options);
            for (options.libs) |lib| try args.append(lib);

            try runLinker(aa, args.items);
        },
        .zig => {
            linkWithZigLld(allocator, linker.exe, options) catch |err| {
                if (err != error.LinkFailed) return err;
                // MSVC import libraries may be unavailable; retry through the
                // MinGW driver that understands `-lkernel32`.
                try linkWithZigCc(allocator, linker.exe, options);
            };
        },
    }
}
