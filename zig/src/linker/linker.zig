const std = @import("std");
const builtin = @import("builtin");
const native = @import("native.zig");
const elf_native = @import("elf_native.zig");

pub const LinkMode = enum {
    exe,
    dll,
};

pub const Target = enum {
    windows,
    linux,
};

pub const LinkOptions = struct {
    obj_path: []const u8,
    output_path: []const u8,
    entry: []const u8 = "bplus_start",
    subsystem: []const u8 = "console",
    mode: LinkMode = .exe,
    target: Target = .windows,
    lib_dirs: []const []const u8 = &.{},
    libs: []const []const u8 = &.{},
    extra_objs: []const []const u8 = &.{},
};

/// Resolve lld-link.exe: BPC_LLD -> PATH -> default LLVM install directories.
/// Only used when the external linker is explicitly requested (BPC_USE_LLD=1).
pub fn findLld(allocator: std.mem.Allocator) ?[]const u8 {
    if (builtin.os.tag != .windows) return null;
    return @import("windows.zig").findLld(allocator);
}

fn useExternalLinker(allocator: std.mem.Allocator) bool {
    const value = std.process.getEnvVarOwned(allocator, "BPC_USE_LLD") catch return false;
    defer allocator.free(value);
    return value.len > 0 and !std.mem.eql(u8, value, "0");
}

/// Links bpc output into an executable image.
///
/// Windows: our own COFF->PE linker (`native.zig`), no LLVM/lld/import libs.
///          `BPC_USE_LLD=1` switches to the external lld-link fallback.
/// Linux:   our own ELF64 linker (`elf_native.zig`), always native.
pub fn link(allocator: std.mem.Allocator, options: LinkOptions) !void {
    if (options.target == .linux) {
        var paths = std.ArrayList([]const u8).init(allocator);
        defer paths.deinit();
        try paths.append(options.obj_path);
        for (options.extra_objs) |p| try paths.append(p);
        return elf_native.linkFiles(allocator, paths.items, options.output_path, .{
            .entry = options.entry,
            .verbose = true,
        });
    }

    if (comptime builtin.os.tag != .windows) return error.UnsupportedPlatform;

    if (useExternalLinker(allocator)) {
        return @import("windows.zig").linkWithLld(allocator, .{
            .obj_path = options.obj_path,
            .output_path = options.output_path,
            .entry = options.entry,
            .subsystem = options.subsystem,
            .mode = if (options.mode == .dll) .dll else .exe,
            .lib_dirs = options.lib_dirs,
            .libs = options.libs,
            .extra_objs = options.extra_objs,
        });
    }

    var objs = std.ArrayList([]const u8).init(allocator);
    defer objs.deinit();

    const main_obj = try std.fs.cwd().readFileAlloc(allocator, options.obj_path, 256 * 1024 * 1024);
    defer allocator.free(main_obj);
    try objs.append(main_obj);

    var extra = std.ArrayList([]u8).init(allocator);
    defer {
        for (extra.items) |e| allocator.free(e);
        extra.deinit();
    }
    for (options.extra_objs) |path| {
        const bytes = try std.fs.cwd().readFileAlloc(allocator, path, 256 * 1024 * 1024);
        try extra.append(bytes);
        try objs.append(bytes);
    }

    const image = try native.linkObjects(allocator, objs.items, .{
        .entry = options.entry,
        .is_dll = options.mode == .dll,
        .subsystem = if (std.mem.eql(u8, options.subsystem, "console")) 3 else 2,
    });
    defer allocator.free(image);

    try std.fs.cwd().writeFile(.{ .sub_path = options.output_path, .data = image });
}
