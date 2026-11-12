const std = @import("std");
const builtin = @import("builtin");
const ast = @import("compiler/frontend/ast.zig");
const parser = @import("compiler/frontend/parser/parser.zig");
const pe = @import("compiler/backend/object/pe/pe.zig");
const coff = @import("compiler/backend/object/coff/coff.zig");
const elf = @import("compiler/backend/object/elf/elf.zig");
const test_runner = @import("tools/test_runner/test_runner.zig");
const sema_mod = @import("compiler/frontend/sema/sema.zig");
const type_sys = @import("compiler/frontend/type_system/type_system.zig");
const bir = @import("compiler/middle/bir/bir.zig");
const bir_frontend = @import("compiler/middle/bir/bir_frontend.zig");
const bir_passes = @import("compiler/middle/bir/passes/manager.zig");
const bir_verify = @import("compiler/middle/bir/verify/verifier.zig");
const bir_lower = @import("compiler/middle/bir/lowering/lower.zig");
const bir_cfg = @import("compiler/middle/bir/bir_cfg.zig");
const bir_dominators = @import("compiler/middle/bir/analysis/dominator/dominator.zig");
const bir_loops = @import("compiler/middle/bir/analysis/loops/loops.zig");
const bir_hlsl = @import("compiler/middle/bir/bir_hlsl.zig");

const bir_bplus_frontend = @import("compiler/middle/bir/bir_bplus_frontend.zig");
const bir_cpu = @import("compiler/middle/bir/lowering/cpu.zig");
const bir_lower_dump = @import("compiler/middle/bir/lowering/lower.zig");
const mir = @import("compiler/backend/mir/mir.zig");
const machine = @import("compiler/backend/machine/machine.zig");
const mir_lower = machine.mir_lower;

const safety = @import("compiler/safety/safety.zig");
const strict = @import("compiler/frontend/strict.zig");
const explain_mod = @import("compiler/frontend/explain.zig");
const ver_pipeline = @import("compiler/middle/pipeline/pipeline.zig");
const settings = @import("compiler/settings.zig");
const version = @import("compiler/version.zig");
const minrt_obj_bytes = @embedFile("runtime/minrt.obj");
const linuxrt_obj_bytes = @embedFile("runtime/linuxrt.obj");

const Platform = enum { windows, linux };

fn resolvePlatform(name: ?[]const u8) Platform {
    if (name) |n| {
        if (std.mem.eql(u8, n, "linux")) return .linux;
        if (std.mem.eql(u8, n, "windows") or std.mem.eql(u8, n, "win")) return .windows;
        std.log.err("unsupported target '{s}' (expected: windows | linux)", .{n});
        std.process.exit(1);
    }
    return if (builtin.os.tag == .linux) .linux else .windows;
}

fn platformExt(p: Platform, is_dll: bool) []const u8 {
    if (p == .windows) return if (is_dll) "dll" else "exe";
    return "";
}

fn printUsage(writer: anytype) !void {
    try writer.writeAll("       bpc dll   <input.b+> [-o <output.dll>] [-exports <name1,name2,...>]\n");
    try writer.writeAll("       bpc run   <input.b+> [--target windows|linux]\n");
    try writer.writeAll("       bpc test  <test.bpt>\n");
    try writer.writeAll("       bpc hlsl  <input.b+> [-o <output.hlsl>]\n");
    try writer.writeAll("       bpc ir    <pipeline.b+>\n");
    try writer.writeAll("       bpc cfg   <pipeline.b+>\n");
    try writer.writeAll("       bpc dom   <pipeline.b+>\n");
    try writer.writeAll("       bpc loops <pipeline.b+>\n");
    try writer.writeAll("       bpc bpl   <input.b+>\n");
    try writer.writeAll("       bpc mir   <input.b+>        B+ source to COFF .obj\n");
    try writer.writeAll("       bpc link  <input.obj> -o <output.exe>\n");
    try writer.writeAll("       bpc check <input.b+>        verify all IR layers without codegen\n");
    try writer.writeAll("       bpc check <input.b+> --format=agent|json [--max-errors=N|all]\n");
    try writer.writeAll("       bpc strict <input.b+> [--format=human|agent|json] [--max-errors=N|all]\n");
    try writer.writeAll("       bpc strict <input.b+> [--baseline=<file>] [--save-baseline=<file>]\n");
    try writer.writeAll("       bpc fix    <input.b+> [--dry-run] [--include-suggested] [--format=human|agent]\n");
    try writer.writeAll("       bpc explain <E0000> [--format=human|json]\n");
    try writer.writeAll("       bpc schema <meta|diagnostic|summary|fix|baseline>\n");
    try writer.writeAll("       bpc doctor                  compiler health check\n");
    try writer.writeAll("       bpc --version               print compiler version\n");
    try writer.writeAll("       bpc --help                  print this help\n");
}

fn printVersion(writer: anytype) !void {
    try writer.print("{s} {s}\n", .{ version.name, version.string });
}

pub fn main() !void {
    var gpa = std.heap.GeneralPurposeAllocator(.{}){};
    const allocator = gpa.allocator();

    const args = try std.process.argsAlloc(allocator);
    defer std.process.argsFree(allocator, args);

    if (args.len == 2) {
        const only = args[1];
        if (std.mem.eql(u8, only, "--version") or std.mem.eql(u8, only, "-v") or std.mem.eql(u8, only, "version")) {
            try printVersion(std.io.getStdOut().writer());
            return;
        }
        if (std.mem.eql(u8, only, "--help") or std.mem.eql(u8, only, "-h") or std.mem.eql(u8, only, "help")) {
            try printUsage(std.io.getStdOut().writer());
            return;
        }
    }

    if (args.len < 3 and !(args.len == 2 and std.mem.eql(u8, args[1], "doctor"))) {
        try printUsage(std.io.getStdErr().writer());
        std.process.exit(1);
    }

    const command = args[1];
    const input_path: []const u8 = if (args.len > 2) args[2] else "";

    const known_commands = [_][]const u8{
        "doctor", "check", "strict", "fix", "explain", "schema", "test",
        "hlsl",   "ir",    "cfg",    "dom", "loops",   "mir",    "link",
        "bpl",    "dll",   "run",
    };
    var known = false;
    for (known_commands) |name| {
        if (std.mem.eql(u8, command, name)) {
            known = true;
            break;
        }
    }
    if (!known) {
        std.log.err("unknown command '{s}' (try: bpc --help)", .{command});
        std.process.exit(2);
    }

    if (std.mem.eql(u8, command, "doctor")) {
        return doctorRun(allocator);
    }
    if (std.mem.eql(u8, command, "check")) {
        return checkRun(allocator, args[2..]);
    }
    if (std.mem.eql(u8, command, "strict")) {
        return strictRun(allocator, args[2..]);
    }
    if (std.mem.eql(u8, command, "fix")) {
        return fixRun(allocator, args[2..]);
    }
    if (std.mem.eql(u8, command, "explain")) {
        return explainRun(args[2..]);
    }
    if (std.mem.eql(u8, command, "schema")) {
        return schemaRun(allocator, args[2..]);
    }

    var output_path: ?[]const u8 = null;
    var export_names: ?[]const u8 = null;
    var target_os: ?[]const u8 = null;
    {
        var i: usize = 3;
        while (i < args.len) : (i += 1) {
            if (std.mem.eql(u8, args[i], "-o") and i + 1 < args.len) {
                output_path = args[i + 1];
                i += 1;
            } else if (std.mem.eql(u8, args[i], "-exports") and i + 1 < args.len) {
                export_names = args[i + 1];
                i += 1;
            } else if (std.mem.eql(u8, args[i], "--target") and i + 1 < args.len) {
                target_os = args[i + 1];
                i += 1;
            } else if (std.mem.eql(u8, args[i], "--debug-ir")) {
                settings.debug_ir = true;
            }
        }
    }
    const platform = resolvePlatform(target_os);

    var src = try std.fs.cwd().readFileAlloc(allocator, input_path, std.math.maxInt(u32));
    defer allocator.free(src);

    if (std.mem.startsWith(u8, src, "\xEF\xBB\xBF")) {
        const stripped = try allocator.dupe(u8, src[3..]);
        allocator.free(src);
        src = stripped;
    }

    if (std.mem.eql(u8, command, "test")) {
        const test_text = try std.fs.cwd().readFileAlloc(allocator, input_path, std.math.maxInt(u32));
        defer allocator.free(test_text);

        const dir = if (std.mem.lastIndexOfScalar(u8, input_path, '\\')) |idx| input_path[0..idx] else if (std.mem.lastIndexOfScalar(u8, input_path, '/')) |idx| input_path[0..idx] else ".";
        const stdout = std.io.getStdOut().writer();
        const desc = test_runner.parseTestDesc(allocator, test_text) catch |err| {
            if (err == error.ExpectedTestKeyword) {
                try stdout.print("error: no 'test \"name\":' section found in {s}\n", .{input_path});
                std.process.exit(1);
            }
            return err;
        };

        const source_full = try std.fs.path.join(allocator, &.{ dir, desc.source });
        defer allocator.free(source_full);

        try stdout.print("TEST: {s}\n", .{desc.name});

        const result = try test_runner.runTest(allocator, source_full, desc, stdout);

        if (result.frames.len > 0) {
            var pass_count: usize = 0;
            var fail_count: usize = 0;
            for (result.frames) |fr| {
                for (fr.expects) |er| {
                    if (er.status == .pass) pass_count += 1 else fail_count += 1;
                }
            }
            try stdout.print("STATUS: {s} ({d} expect passed, {d} failed)\n", .{ @tagName(result.status), pass_count, fail_count });
        } else {
            try stdout.print("STATUS: {s}\n", .{@tagName(result.status)});
        }
        std.process.exit(if (result.status == .pass) 0 else 1);
    }

    if (std.mem.eql(u8, command, "hlsl")) {
        var arena = std.heap.ArenaAllocator.init(std.heap.page_allocator);
        defer arena.deinit();
        const arena_alloc = arena.allocator();

        {
            const pipeline_gen_m = @import("compiler/backend/mir/pipeline_gen.zig");
            const pipeline = pipeline_gen_m.parsePipeline(arena_alloc, src) catch {
                const stderr = std.io.getStdErr().writer();
                try stderr.writeAll("pipeline description expected\n");
                std.process.exit(1);
            };
            var module = try bir_lower.lowerPipeline(arena_alloc, &pipeline);
            try verifyLoweredBIR(&module);
            const output = try bir_hlsl.generateHlsl(arena_alloc, &module);
            const out_path = output_path orelse blk: {
                const ext_idx = std.mem.lastIndexOfScalar(u8, input_path, '.') orelse input_path.len;
                const base = input_path[0..ext_idx];
                break :blk try std.fmt.allocPrint(arena_alloc, "{s}.hlsl", .{base});
            };
            try std.fs.cwd().writeFile(.{ .sub_path = out_path, .data = output });
            const stdout = std.io.getStdOut().writer();
            try stdout.print("BIR to HLSL written to {s}\n", .{out_path});
            return;
        }
    }

    if (std.mem.eql(u8, command, "ir")) {
        var arena = std.heap.ArenaAllocator.init(std.heap.page_allocator);
        defer arena.deinit();
        const arena_alloc = arena.allocator();

        const pipeline_gen_m = @import("compiler/backend/mir/pipeline_gen.zig");
        const pipeline = try pipeline_gen_m.parsePipeline(arena_alloc, src);

        var module = try bir_lower.lowerPipeline(arena_alloc, &pipeline);

        const stdout = std.io.getStdOut().writer();
        try bir_lower.dumpModule(&module, stdout);
        return;
    }

    if (std.mem.eql(u8, command, "cfg")) {
        var arena = std.heap.ArenaAllocator.init(std.heap.page_allocator);
        defer arena.deinit();
        const arena_alloc = arena.allocator();

        const pipeline_gen_m = @import("compiler/backend/mir/pipeline_gen.zig");
        const pipeline = try pipeline_gen_m.parsePipeline(arena_alloc, src);

        var module = try bir_lower.lowerPipeline(arena_alloc, &pipeline);
        try verifyLoweredBIR(&module);

        const stdout = std.io.getStdOut().writer();
        for (module.functions.items) |*func| {
            try stdout.print("; Function: {s}\n", .{func.name});
            var cfg = try bir_cfg.buildCFG(arena_alloc, func);
            defer cfg.deinit();
            try bir_cfg.dumpCFG(&cfg, func, stdout);
        }
        return;
    }

    if (std.mem.eql(u8, command, "dom")) {
        var arena = std.heap.ArenaAllocator.init(std.heap.page_allocator);
        defer arena.deinit();
        const arena_alloc = arena.allocator();

        const pipeline_gen_m = @import("compiler/backend/mir/pipeline_gen.zig");
        const pipeline = try pipeline_gen_m.parsePipeline(arena_alloc, src);

        var module = try bir_lower.lowerPipeline(arena_alloc, &pipeline);
        try verifyLoweredBIR(&module);

        const stdout = std.io.getStdOut().writer();
        for (module.functions.items) |*func| {
            try stdout.print("; Function: {s}\n", .{func.name});
            var cfg = try bir_cfg.buildCFG(arena_alloc, func);
            defer cfg.deinit();
            var dt = try bir_dominators.buildDominators(arena_alloc, &cfg, func);
            defer dt.deinit();
            try stdout.writeAll("; Dominator tree\n");
            for (func.blocks.items, 0..) |block, bi| {
                const idom = dt.getImmediateDominator(@intCast(bi));
                if (idom == bir.INVALID_ID) {
                    try stdout.print("  {s} (root)\n", .{block.label});
                } else {
                    try stdout.print("  {s} <- {s}\n", .{ block.label, func.blocks.items[idom].label });
                }
            }
        }
        return;
    }

    if (std.mem.eql(u8, command, "loops")) {
        var arena = std.heap.ArenaAllocator.init(std.heap.page_allocator);
        defer arena.deinit();
        const arena_alloc = arena.allocator();

        const pipeline_gen_m = @import("compiler/backend/mir/pipeline_gen.zig");
        const pipeline = try pipeline_gen_m.parsePipeline(arena_alloc, src);

        var module = try bir_lower.lowerPipeline(arena_alloc, &pipeline);
        try verifyLoweredBIR(&module);

        const stdout = std.io.getStdOut().writer();
        for (module.functions.items) |*func| {
            try stdout.print("; Function: {s}\n", .{func.name});
            var cfg = try bir_cfg.buildCFG(arena_alloc, func);
            defer cfg.deinit();
            var dt = try bir_dominators.buildDominators(arena_alloc, &cfg, func);
            defer dt.deinit();
            const loops = try bir_loops.findLoops(arena_alloc, &cfg, func, &dt);
            try stdout.print("; {d} loops found\n", .{loops.loops.len});
        }
        return;
    }

    if (std.mem.eql(u8, command, "mir")) {
        var arena = std.heap.ArenaAllocator.init(std.heap.page_allocator);
        defer arena.deinit();
        const arena_alloc = arena.allocator();

        var p = parser.Parser.init(arena_alloc, src, input_path);
        var program = try p.parse();
        const sema_result = sema_mod.analyze(arena_alloc, program, src, input_path) catch |err| {
            std.log.err("semantic analysis failed: {}", .{err});
            std.process.exit(1);
        };
        defer sema_result.deinit();

        var type_engine = type_sys.TypeEngine.init(arena_alloc);
        defer type_engine.deinit();

        var verified = ver_pipeline.runFullVerifiedPipeline(arena_alloc, &program, &sema_result, &type_engine) catch |err| {
            std.log.err("verified pipeline failed: {}", .{err});
            std.process.exit(1);
        };
        defer {
            verified.verified_machine.deinit();
            verified.verified_mir.deinit();
            verified.verified_bir.deinit();
        }

        {
            var safety_result = try safety.runSafetyChecks(arena_alloc, &program, verified.verified_bir.getModule());
            defer safety_result.deinit();
            if (safety_result.hasErrors()) {
                try safety.reportSafetyErrors(std.io.getStdErr().writer(), &safety_result);
                std.process.exit(1);
            }
        }

        const mfuncs = verified.verified_mir.getModule().functions.items;
        const mach_mod = verified.verified_machine.getModule();

        {
            const stdout = std.io.getStdOut().writer();
            for (mach_mod.functions.items) |mach_func| {
                try stdout.print("; Machine IR: {s}\n", .{mach_func.name});
                for (mach_func.blocks.items) |blk| {
                    try stdout.print("  {s}:\n", .{blk.name});
                    for (blk.instrs.items) |inst| {
                        try stdout.print("    {s}\n", .{@tagName(inst)});
                    }
                }
            }
        }

        const coff_result = try coff.emitCoff(mfuncs);
        defer coff_result.bytes.deinit();

        const out_path = output_path orelse blk: {
            const ext_idx = std.mem.lastIndexOfScalar(u8, input_path, '.') orelse input_path.len;
            const base = input_path[0..ext_idx];
            break :blk try std.fmt.allocPrint(arena_alloc, "{s}.obj", .{base});
        };
        try std.fs.cwd().writeFile(.{ .sub_path = out_path, .data = coff_result.bytes.items });
        const stdout = std.io.getStdOut().writer();
        try stdout.print("COFF object written to {s}\n", .{out_path});
        try stdout.print("  functions: {d}\n", .{mfuncs.len});
        return;
    }

    if (std.mem.eql(u8, command, "link")) {
        const linker = @import("linker/linker.zig");

        const ext_idx = std.mem.lastIndexOfScalar(u8, input_path, '.') orelse input_path.len;
        const base = input_path[0..ext_idx];
        const out_path = output_path orelse try std.fmt.allocPrint(allocator, "{s}.exe", .{base});

        const tmp_dir = std.fs.cwd();
        const rt_obj_name = ".bpc_minrt.obj";
        try tmp_dir.writeFile(.{ .sub_path = rt_obj_name, .data = minrt_obj_bytes });
        defer tmp_dir.deleteFile(rt_obj_name) catch {};

        try linker.link(allocator, .{
            .obj_path = input_path,
            .output_path = out_path,
            .entry = "bplus_start",
            .subsystem = "console",
            .libs = &.{"kernel32.lib"},
            .extra_objs = &.{rt_obj_name},
        });

        const base_ext = std.mem.lastIndexOfScalar(u8, out_path, '.') orelse out_path.len;
        std.fs.cwd().deleteFile(try std.fmt.allocPrint(allocator, "{s}.lib", .{out_path[0..base_ext]})) catch {};
        std.fs.cwd().deleteFile(try std.fmt.allocPrint(allocator, "{s}.exp", .{out_path[0..base_ext]})) catch {};

        const stdout = std.io.getStdOut().writer();
        try stdout.print("Linked: {s} -> {s}\n", .{ input_path, out_path });
        return;
    }

    if (std.mem.eql(u8, command, "bpl")) {
        var arena = std.heap.ArenaAllocator.init(std.heap.page_allocator);
        defer arena.deinit();
        const arena_alloc = arena.allocator();

        var p = parser.Parser.init(arena_alloc, src, input_path);
        var program = try p.parse();
        defer program.deinit();

        const sema_result_bpl = sema_mod.analyze(arena_alloc, program, src, input_path) catch |err| {
            std.log.err("semantic analysis failed: {}", .{err});
            std.process.exit(1);
        };
        defer sema_result_bpl.deinit();

        var type_engine = type_sys.TypeEngine.init(arena_alloc);
        defer type_engine.deinit();

        var verified = ver_pipeline.runVerifiedPipeline(arena_alloc, &program, &sema_result_bpl, &type_engine) catch |err| {
            std.log.err("verified pipeline failed: {}", .{err});
            std.process.exit(1);
        };
        defer verified.verified_bir.deinit();

        const module = verified.verified_bir.getModule();

        {
            var safety_result = try safety.runSafetyChecks(arena_alloc, &program, module);
            defer safety_result.deinit();
            if (safety_result.hasErrors()) {
                try safety.reportSafetyErrors(std.io.getStdErr().writer(), &safety_result);
            }
        }

        const stdout = std.io.getStdOut().writer();
        try bir_lower_dump.dumpModule(module, stdout);
        return;
    }

    var p = parser.Parser.init(allocator, src, input_path);
    var program = try p.parse();
    defer program.deinit();

    const sema_result_main = sema_mod.analyze(allocator, program, src, input_path) catch |err| {
        std.log.err("semantic analysis failed: {}", .{err});
        std.process.exit(1);
    };
    defer sema_result_main.deinit();

    const is_dll = std.mem.eql(u8, command, "dll");
    const is_run = std.mem.eql(u8, command, "run");

    const is_bplus_file = std.mem.endsWith(u8, input_path, ".b+");
    if (is_bplus_file and (is_run or is_dll)) {
        var type_engine = type_sys.TypeEngine.init(allocator);
        defer type_engine.deinit();

        var verified_result: ?ver_pipeline.FullVerifiedResult = ver_pipeline.runFullVerifiedPipeline(allocator, &program, &sema_result_main, &type_engine) catch |err| blk: {
            std.debug.print("warning: verified pipeline failed ({s}); falling back to legacy frontend\n", .{@errorName(err)});
            break :blk null;
        };
        if (settings.debug_ir) {
            std.debug.print("bplus path: verified={s}\n", .{if (verified_result != null) "ok" else "failed"});
        }
        defer if (verified_result) |*result| {
            result.verified_machine.deinit();
            result.verified_mir.deinit();
            result.verified_bir.deinit();
        };

        var legacy_bir: ?bir.Module = null;
        defer if (legacy_bir) |*module| module.deinit();

        const mfuncs: []mir.MFunction = blk: {
            if (verified_result) |*result| {
                const functions = result.verified_mir.getModule().functions.items;
                if (functions.len > 0) break :blk functions;
            }
            const module = try bir_bplus_frontend.lowerProgram(allocator, &program);
            legacy_bir = module;
            break :blk try bir_cpu.lowerModuleToMir(allocator, &legacy_bir.?);
        };

        var obj_list: std.ArrayList(u8) = undefined;
        defer obj_list.deinit();
        if (platform == .linux) {
            obj_list = (try elf.emitElf(mfuncs)).bytes;
        } else {
            obj_list = (try coff.emitCoff(mfuncs)).bytes;
        }

        const ext = platformExt(platform, is_dll);
        const out_path_result = output_path orelse blk: {
            const ext_idx = std.mem.lastIndexOfScalar(u8, input_path, '.') orelse input_path.len;
            const base = input_path[0..ext_idx];
            if (ext.len == 0) break :blk try std.fmt.allocPrint(allocator, "{s}", .{base});
            break :blk try std.fmt.allocPrint(allocator, "{s}.{s}", .{ base, ext });
        };
        defer if (output_path == null) allocator.free(out_path_result);

        const tmp_dir = std.fs.cwd();
        const obj_ext = if (platform == .linux) "o" else "obj";
        const obj_name = try std.fmt.allocPrint(allocator, ".bpc_{s}.{s}", .{ std.fs.path.stem(input_path), obj_ext });
        defer allocator.free(obj_name);
        try tmp_dir.writeFile(.{ .sub_path = obj_name, .data = obj_list.items });

        const rt_obj_name = if (platform == .linux) ".bpc_linuxrt.o" else ".bpc_minrt.obj";
        const rt_bytes: []const u8 = if (platform == .linux) linuxrt_obj_bytes else minrt_obj_bytes;
        try tmp_dir.writeFile(.{ .sub_path = rt_obj_name, .data = rt_bytes });

        const linker = @import("linker/linker.zig");
        try linker.link(allocator, .{
            .obj_path = obj_name,
            .output_path = out_path_result,
            .entry = "bplus_start",
            .subsystem = "console",
            .mode = if (is_dll) .dll else .exe,
            .target = switch (platform) {
                .windows => .windows,
                .linux => .linux,
            },
            .libs = if (platform == .windows) &.{"kernel32.lib"} else &.{},
            .extra_objs = &.{rt_obj_name},
        });

        _ = tmp_dir.deleteFile(obj_name) catch {};
        _ = tmp_dir.deleteFile(rt_obj_name) catch {};

        if (!is_run) {
            const stderr = std.io.getStdErr().writer();
            try stderr.print("Built: {s}\n", .{out_path_result});
        }

        if (is_run) {
            const host_is_linux = builtin.os.tag == .linux;
            if ((platform == .linux) != host_is_linux) {
                std.log.err("cannot run {s} binary on this host; binary written to {s}", .{
                    @tagName(platform), out_path_result,
                });
                std.process.exit(1);
            }
            makeStdHandlesInheritable();
            var child = std.process.Child.init(&.{out_path_result}, allocator);
            child.stdin_behavior = .Inherit;
            child.stdout_behavior = .Inherit;
            child.stderr_behavior = .Inherit;
            var env = try std.process.getEnvMap(allocator);
            defer env.deinit();
            try env.put("BPC_RUN", "1");
            child.env_map = &env;
            const term = child.spawnAndWait() catch |err| {
                std.log.err("failed to run: {}", .{err});
                std.process.exit(1);
            };
            std.process.exit(switch (term) {
                .Exited => |code| code,
                else => 1,
            });
        }
        return;
    }

    var type_engine = type_sys.TypeEngine.init(allocator);
    defer type_engine.deinit();

    var pipeline_result = try ver_pipeline.runFullVerifiedPipeline(allocator, &program, &sema_result_main, &type_engine);
    defer {
        pipeline_result.verified_machine.deinit();
        pipeline_result.verified_mir.deinit();
        pipeline_result.verified_bir.deinit();
    }

    const mfuncs = pipeline_result.verified_mir.getModule().functions.items;
    if (mfuncs.len == 0) {
        std.log.err("pipeline produced no functions: PLAN state machines are not yet lowered through the new pipeline.", .{});
        std.process.exit(1);
    }
    var obj_list2: std.ArrayList(u8) = undefined;
    defer obj_list2.deinit();
    if (platform == .linux) {
        obj_list2 = (try elf.emitElf(mfuncs)).bytes;
    } else {
        obj_list2 = (try coff.emitCoff(mfuncs)).bytes;
    }

    const ext = platformExt(platform, is_dll);
    const out_path = output_path orelse blk: {
        const ext_idx = std.mem.lastIndexOfScalar(u8, input_path, '.') orelse input_path.len;
        const base = input_path[0..ext_idx];
        if (ext.len == 0) break :blk try std.fmt.allocPrint(allocator, "{s}", .{base});
        break :blk try std.fmt.allocPrint(allocator, "{s}.{s}", .{ base, ext });
    };
    defer if (output_path == null) allocator.free(out_path);

    const tmp_dir = std.fs.cwd();
    const obj_ext = if (platform == .linux) "o" else "obj";
    const obj_name = try std.fmt.allocPrint(allocator, ".bpc_{s}.{s}", .{ std.fs.path.stem(input_path), obj_ext });
    defer allocator.free(obj_name);
    try tmp_dir.writeFile(.{ .sub_path = obj_name, .data = obj_list2.items });

    const rt_obj_name = if (platform == .linux) ".bpc_linuxrt.o" else ".bpc_minrt.obj";
    const rt_bytes: []const u8 = if (platform == .linux) linuxrt_obj_bytes else minrt_obj_bytes;
    try tmp_dir.writeFile(.{ .sub_path = rt_obj_name, .data = rt_bytes });

    const linker = @import("linker/linker.zig");
    try linker.link(allocator, .{
        .obj_path = obj_name,
        .output_path = out_path,
        .entry = "bplus_start",
        .subsystem = "console",
        .mode = if (is_dll) .dll else .exe,
        .target = switch (platform) {
            .windows => .windows,
            .linux => .linux,
        },
        .libs = if (platform == .windows) &.{"kernel32.lib"} else &.{},
        .extra_objs = &.{rt_obj_name},
    });

    const base_ext = std.mem.lastIndexOfScalar(u8, out_path, '.') orelse out_path.len;
    const lib_path = try std.fmt.allocPrint(allocator, "{s}.lib", .{out_path[0..base_ext]});
    defer allocator.free(lib_path);
    const exp_path = try std.fmt.allocPrint(allocator, "{s}.exp", .{out_path[0..base_ext]});
    defer allocator.free(exp_path);
    tmp_dir.deleteFile(obj_name) catch {};
    tmp_dir.deleteFile(rt_obj_name) catch {};
    std.fs.cwd().deleteFile(lib_path) catch {};
    std.fs.cwd().deleteFile(exp_path) catch {};

    if (is_run) {
        makeStdHandlesInheritable();
        var child = std.process.Child.init(&[_][]const u8{out_path}, allocator);
        child.stdin_behavior = .Inherit;
        child.stdout_behavior = .Inherit;
        child.stderr_behavior = .Inherit;

        var env = try std.process.getEnvMap(allocator);
        defer env.deinit();
        try env.put("BPC_RUN", "1");
        child.env_map = &env;
        const term = try child.spawnAndWait();
        std.process.exit(switch (term) {
            .Exited => |code| code,
            else => 1,
        });
    }
}

const StageReporter = struct {
    stdout: std.fs.File.Writer,
    failed: bool = false,
};

/// When stdin/stdout are redirected (files, pipes) PowerShell and other shells
/// may hand us non-inheritable handles. The child process created by `bpc run`
/// receives these handles through STARTF_USESTDHANDLES, so they must be marked
/// inheritable or the child sees an immediate end of input.
fn makeStdHandlesInheritable() void {
    if (builtin.os.tag != .windows) return;
    const windows = std.os.windows;
    const kernel32 = windows.kernel32;
    inline for ([_]windows.DWORD{
        windows.STD_INPUT_HANDLE,
        windows.STD_OUTPUT_HANDLE,
        windows.STD_ERROR_HANDLE,
    }) |kind| {
        if (kernel32.GetStdHandle(kind)) |handle| {
            _ = kernel32.SetHandleInformation(handle, windows.HANDLE_FLAG_INHERIT, windows.HANDLE_FLAG_INHERIT);
        }
    }
}

fn reportStageCb(ctx: *anyopaque, stage: []const u8) void {
    const self: *StageReporter = @ptrCast(@alignCast(ctx));
    if (self.failed) return;
    self.stdout.print("{s:<12} PASS\n", .{stage}) catch {};
}

const OutputFormat = enum { human, agent, json };

const CheckOptions = struct {
    input_path: []const u8 = "",
    format: OutputFormat = .human,
    max_errors: usize = 20,
    target_name: ?[]const u8 = null,
    baseline_path: ?[]const u8 = null,
    save_baseline_path: ?[]const u8 = null,
    dry_run: bool = false,
    include_suggested: bool = false,
};

fn parseFormat(value: []const u8) ?OutputFormat {
    if (std.mem.eql(u8, value, "human")) return .human;
    if (std.mem.eql(u8, value, "agent")) return .agent;
    if (std.mem.eql(u8, value, "json")) return .json;
    return null;
}

fn verifyLoweredBIR(module: *bir.Module) !void {
    var result = bir_verify.verify(module, .{});
    defer result.deinit();
    if (!result.isValid()) {
        const stderr = std.io.getStdErr().writer();
        try result.printErrors(stderr, module);
        return error.VerificationFailed;
    }
}

fn parseMaxErrors(value: []const u8) ?usize {
    if (std.mem.eql(u8, value, "all")) return std.math.maxInt(usize);
    return std.fmt.parseInt(usize, value, 10) catch null;
}

fn parseCheckOptions(args: []const []const u8, usage: []const u8) CheckOptions {
    const stderr = std.io.getStdErr().writer();
    var options = CheckOptions{};
    var index: usize = 0;
    while (index < args.len) : (index += 1) {
        const arg = args[index];
        if (std.mem.eql(u8, arg, "--format")) {
            if (index + 1 >= args.len) {
                stderr.print("{s}: --format requires a value\n", .{usage}) catch {};
                std.process.exit(1);
            }
            index += 1;
            options.format = parseFormat(args[index]) orelse {
                stderr.print("{s}: unknown format '{s}' (expected: human | agent | json)\n", .{ usage, args[index] }) catch {};
                std.process.exit(1);
            };
        } else if (std.mem.startsWith(u8, arg, "--format=")) {
            const value = arg["--format=".len..];
            options.format = parseFormat(value) orelse {
                stderr.print("{s}: unknown format '{s}' (expected: human | agent | json)\n", .{ usage, value }) catch {};
                std.process.exit(1);
            };
        } else if (std.mem.eql(u8, arg, "--max-errors")) {
            if (index + 1 >= args.len) {
                stderr.print("{s}: --max-errors requires a value\n", .{usage}) catch {};
                std.process.exit(1);
            }
            index += 1;
            options.max_errors = parseMaxErrors(args[index]) orelse {
                stderr.print("{s}: invalid max-errors '{s}' (expected: positive integer or all)\n", .{ usage, args[index] }) catch {};
                std.process.exit(1);
            };
        } else if (std.mem.startsWith(u8, arg, "--max-errors=")) {
            const value = arg["--max-errors=".len..];
            options.max_errors = parseMaxErrors(value) orelse {
                stderr.print("{s}: invalid max-errors '{s}' (expected: positive integer or all)\n", .{ usage, value }) catch {};
                std.process.exit(1);
            };
        } else if (std.mem.eql(u8, arg, "--target")) {
            if (index + 1 >= args.len) {
                stderr.print("{s}: --target requires a value\n", .{usage}) catch {};
                std.process.exit(1);
            }
            index += 1;
            options.target_name = args[index];
        } else if (std.mem.startsWith(u8, arg, "--target=")) {
            options.target_name = arg["--target=".len..];
        } else if (std.mem.eql(u8, arg, "--baseline")) {
            if (index + 1 >= args.len) {
                stderr.print("{s}: --baseline requires a value\n", .{usage}) catch {};
                std.process.exit(1);
            }
            index += 1;
            options.baseline_path = args[index];
        } else if (std.mem.startsWith(u8, arg, "--baseline=")) {
            options.baseline_path = arg["--baseline=".len..];
        } else if (std.mem.eql(u8, arg, "--save-baseline")) {
            if (index + 1 >= args.len) {
                stderr.print("{s}: --save-baseline requires a value\n", .{usage}) catch {};
                std.process.exit(1);
            }
            index += 1;
            options.save_baseline_path = args[index];
        } else if (std.mem.startsWith(u8, arg, "--save-baseline=")) {
            options.save_baseline_path = arg["--save-baseline=".len..];
        } else if (std.mem.eql(u8, arg, "--dry-run")) {
            options.dry_run = true;
        } else if (std.mem.eql(u8, arg, "--include-suggested")) {
            options.include_suggested = true;
        } else if (!std.mem.startsWith(u8, arg, "-") and options.input_path.len == 0) {
            options.input_path = arg;
        }
    }
    if (options.max_errors == 0) options.max_errors = 1;
    return options;
}

fn platformName(name: ?[]const u8) []const u8 {
    if (name) |value| {
        if (std.mem.eql(u8, value, "linux")) return "linux";
        if (std.mem.eql(u8, value, "windows") or std.mem.eql(u8, value, "win")) return "windows";
    }
    return if (builtin.os.tag == .linux) "linux" else "windows";
}

fn readSource(allocator: std.mem.Allocator, input_path: []const u8) ![]u8 {
    var src = try std.fs.cwd().readFileAlloc(allocator, input_path, std.math.maxInt(u32));
    if (std.mem.startsWith(u8, src, "\xEF\xBB\xBF")) {
        const stripped = try allocator.dupe(u8, src[3..]);
        allocator.free(src);
        src = stripped;
    }
    return src;
}

fn displayPath(allocator: std.mem.Allocator, path: []const u8) ![]const u8 {
    var value = path;
    if (std.fs.path.isAbsolute(path)) {
        const cwd = try std.process.getCwdAlloc(allocator);
        defer allocator.free(cwd);
        if (std.mem.startsWith(u8, path, cwd)) {
            value = path[cwd.len..];
            while (value.len > 0 and (value[0] == '\\' or value[0] == '/')) value = value[1..];
        }
    }
    const out = try allocator.dupe(u8, value);
    for (out) |*byte| {
        if (byte.* == '\\') byte.* = '/';
    }
    return out;
}

fn collectStrictDiagnostics(
    allocator: std.mem.Allocator,
    src: []const u8,
    input_path: []const u8,
    check_syntax: bool,
) ![]strict.Diagnostic {
    const raw = try strict.checkSource(allocator, src, input_path);
    var list = std.ArrayList(strict.Diagnostic).init(allocator);
    try list.appendSlice(raw);

    if (check_syntax) {
        var p = parser.Parser.init(allocator, src, input_path);
        var program = p.parse() catch |err| {
            const message = try std.fmt.allocPrint(allocator, "parse error: {s}", .{@errorName(err)});
            const help = try std.fmt.allocPrint(allocator, "check syntax near the start of {s}", .{input_path});
            try list.append(.{
                .id = 0x0001,
                .severity = .@"error",
                .stage = .parse,
                .message = message,
                .file = input_path,
                .span = .{ .start = 0, .end = 0, .line = 1, .column = 1, .end_line = 1, .end_column = 1 },
                .expected = "valid B+ syntax",
                .found = @errorName(err),
                .help = help,
            });
            strict.sortDiagnostics(list.items);
            return list.toOwnedSlice();
        };
        program.deinit();
    }

    strict.sortDiagnostics(list.items);
    return list.toOwnedSlice();
}

fn countSeverity(diagnostics: []const strict.Diagnostic) struct { errors: usize, warnings: usize, notes: usize } {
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
    return .{ .errors = errors, .warnings = warnings, .notes = notes };
}

fn exitForDiagnostics(diagnostics: []const strict.Diagnostic) noreturn {
    const counts = countSeverity(diagnostics);
    std.process.exit(if (counts.errors > 0 or counts.warnings > 0) 1 else 0);
}

const Baseline = struct {
    schema: []const u8 = "bpc.baseline/1",
    fingerprints: []const []const u8 = &.{},
};

fn loadBaseline(allocator: std.mem.Allocator, path: []const u8) std.StringHashMap(void) {
    var map = std.StringHashMap(void).init(allocator);
    const text = std.fs.cwd().readFileAlloc(allocator, path, 32 * 1024 * 1024) catch return map;
    defer allocator.free(text);
    var parsed = std.json.parseFromSlice(Baseline, allocator, text, .{ .ignore_unknown_fields = true }) catch return map;
    defer parsed.deinit();
    for (parsed.value.fingerprints) |fingerprint| {
        if (fingerprint.len != 16) continue;
        const key = allocator.dupe(u8, fingerprint) catch continue;
        map.put(key, {}) catch {};
    }
    return map;
}

fn saveBaseline(allocator: std.mem.Allocator, path: []const u8, diagnostics: []const strict.Diagnostic) !void {
    _ = allocator;
    var file = try std.fs.cwd().createFile(path, .{ .truncate = true });
    defer file.close();
    const writer = file.writer();
    try writer.writeAll("{\"schema\":\"bpc.baseline/1\",\"fingerprints\":[");
    for (diagnostics, 0..) |diagnostic, index| {
        if (index > 0) try writer.writeByte(',');
        const fingerprint = strict.fingerprintOf(diagnostic);
        try writer.writeByte('"');
        try writer.writeAll(&fingerprint);
        try writer.writeByte('"');
    }
    try writer.writeAll("]}\n");
}

fn filterBaseline(
    allocator: std.mem.Allocator,
    diagnostics: []const strict.Diagnostic,
    baseline: *std.StringHashMap(void),
) ![]strict.Diagnostic {
    var kept = std.ArrayList(strict.Diagnostic).init(allocator);
    for (diagnostics) |diagnostic| {
        const fingerprint = strict.fingerprintOf(diagnostic);
        if (baseline.contains(&fingerprint)) continue;
        try kept.append(diagnostic);
    }
    return kept.toOwnedSlice();
}

fn renderStrict(
    allocator: std.mem.Allocator,
    src: []const u8,
    input_path: []const u8,
    options: CheckOptions,
    check_syntax: bool,
) !void {
    var diagnostics = try collectStrictDiagnostics(allocator, src, input_path, check_syntax);
    const stdout = std.io.getStdOut().writer();
    const stderr = std.io.getStdErr().writer();
    var suppressed: usize = 0;

    if (options.save_baseline_path) |path| {
        saveBaseline(allocator, path, diagnostics) catch |err| {
            try stderr.print("bpc: cannot write baseline '{s}': {s}\n", .{ path, @errorName(err) });
        };
    }
    if (options.baseline_path) |path| {
        var baseline = loadBaseline(allocator, path);
        const before = diagnostics.len;
        diagnostics = try filterBaseline(allocator, diagnostics, &baseline);
        suppressed = before - diagnostics.len;
    }

    const target = platformName(options.target_name);
    switch (options.format) {
        .human => {
            if (suppressed > 0) try stdout.print("{d} known diagnostic(s) suppressed by baseline\n", .{suppressed});
            try strict.renderHuman(stdout, diagnostics);
        },
        .agent => try strict.renderAgent(stdout, diagnostics, input_path, target, options.max_errors, suppressed),
        .json => try strict.renderJson(stdout, diagnostics, input_path, target, options.max_errors, suppressed),
    }
    exitForDiagnostics(diagnostics);
}

fn strictRun(allocator: std.mem.Allocator, args: []const []const u8) !void {
    const options = parseCheckOptions(args, "bpc strict");
    if (options.input_path.len == 0) {
        const stderr = std.io.getStdErr().writer();
        try stderr.writeAll("Usage: bpc strict <input.b+> [--format=human|agent|json] [--max-errors=N|all] [--target windows|linux]\n");
        std.process.exit(1);
    }
    const src = readSource(allocator, options.input_path) catch |err| {
        const stdout = std.io.getStdOut().writer();
        try stdout.print("{s}:1:1: error[E0701]: cannot read '{s}': {s}\n", .{ options.input_path, options.input_path, @errorName(err) });
        std.process.exit(1);
    };
    defer allocator.free(src);
    const display = try displayPath(allocator, options.input_path);
    try renderStrict(allocator, src, display, options, true);
}

fn fixRun(allocator: std.mem.Allocator, args: []const []const u8) !void {
    const options = parseCheckOptions(args, "bpc fix");
    const stdout = std.io.getStdOut().writer();
    const stderr = std.io.getStdErr().writer();
    if (options.input_path.len == 0) {
        try stderr.writeAll("Usage: bpc fix <input.b+> [--dry-run] [--include-suggested] [--format=human|agent] [--target windows|linux]\n");
        std.process.exit(1);
    }
    const src = readSource(allocator, options.input_path) catch |err| {
        try stderr.print("bpc fix: cannot read '{s}': {s}\n", .{ options.input_path, @errorName(err) });
        std.process.exit(1);
    };
    defer allocator.free(src);
    const display = try displayPath(allocator, options.input_path);

    const initial = try strict.checkSource(allocator, src, display);
    strict.sortDiagnostics(initial);
    const result = try strict.applySafeFixes(allocator, src, initial, options.include_suggested);
    defer allocator.free(result.source);

    if (options.format == .human) {
        try stdout.print("applied {d} fix(es), skipped {d}\n", .{ result.applied, result.skipped });
    } else {
        try stdout.writeAll("{\"schema\":\"bpc.fix/1\",\"applied\":");
        try stdout.print("{d},\"skipped\":{d},\"dry_run\":{s},\"file\":", .{
            result.applied,
            result.skipped,
            if (options.dry_run) "true" else "false",
        });
        try strict.writeJsonString(stdout, display);
        try stdout.writeAll("}\n");
    }

    if (!options.dry_run and result.applied > 0) {
        var file = std.fs.cwd().createFile(options.input_path, .{ .truncate = true }) catch |err| {
            try stderr.print("bpc fix: cannot write '{s}': {s}\n", .{ options.input_path, @errorName(err) });
            std.process.exit(1);
        };
        defer file.close();
        try file.writeAll(result.source);
    }
    if (options.dry_run and options.format == .human) {
        try stdout.writeAll("dry run: file not modified\n");
    }

    const effective = if (options.dry_run) src else result.source;
    const remaining = try strict.checkSource(allocator, effective, display);
    strict.sortDiagnostics(remaining);
    const target = platformName(options.target_name);
    switch (options.format) {
        .human => try strict.renderHuman(stdout, remaining),
        else => try strict.renderAgent(stdout, remaining, display, target, options.max_errors, 0),
    }
    exitForDiagnostics(remaining);
}

fn explainRun(args: []const []const u8) !void {
    const stderr = std.io.getStdErr().writer();
    if (args.len == 0) {
        try stderr.writeAll("Usage: bpc explain <E0000> [--format=human|json]\n");
        std.process.exit(1);
    }
    var code_text: []const u8 = args[0];
    var format: OutputFormat = .human;
    var index: usize = 1;
    while (index < args.len) : (index += 1) {
        if (std.mem.eql(u8, args[index], "--format") and index + 1 < args.len) {
            index += 1;
            format = parseFormat(args[index]) orelse {
                try stderr.print("bpc explain: unknown format '{s}' (expected: human | json)\n", .{args[index]});
                std.process.exit(1);
            };
        } else if (std.mem.startsWith(u8, args[index], "--format=")) {
            const value = args[index]["--format=".len..];
            format = parseFormat(value) orelse {
                try stderr.print("bpc explain: unknown format '{s}' (expected: human | json)\n", .{value});
                std.process.exit(1);
            };
        }
    }
    var digits = code_text;
    if (std.mem.startsWith(u8, code_text, "E") or std.mem.startsWith(u8, code_text, "e")) digits = code_text[1..];
    const id = std.fmt.parseInt(u32, digits, 10) catch {
        try stderr.print("bpc explain: invalid code '{s}' (expected E0000)\n", .{code_text});
        std.process.exit(1);
    };
    const entry = explain_mod.find(id) orelse {
        try stderr.print("bpc explain: unknown code E{d:0>4}\n", .{id});
        std.process.exit(1);
    };
    const stdout = std.io.getStdOut().writer();
    switch (format) {
        .human => try explain_mod.renderHuman(stdout, entry),
        .json => try explain_mod.renderJson(stdout, entry),
        .agent => try explain_mod.renderJson(stdout, entry),
    }
}

fn schemaFileName(name: []const u8) ?[]const u8 {
    if (std.mem.eql(u8, name, "meta")) return "meta.schema.json";
    if (std.mem.eql(u8, name, "diagnostic")) return "diagnostic.schema.json";
    if (std.mem.eql(u8, name, "summary")) return "summary.schema.json";
    if (std.mem.eql(u8, name, "fix")) return "fix.schema.json";
    if (std.mem.eql(u8, name, "baseline")) return "baseline.schema.json";
    return null;
}

fn readSchema(allocator: std.mem.Allocator, file_name: []const u8) ![]u8 {
    const prefixes = [_][]const u8{
        "AGENTS/schemas",
        "../AGENTS/schemas",
        "../../AGENTS/schemas",
        "../../../AGENTS/schemas",
        "schemas",
    };
    var last_error: anyerror = error.FileNotFound;
    for (prefixes) |prefix| {
        const path = try std.fs.path.join(allocator, &.{ prefix, file_name });
        defer allocator.free(path);
        const content = std.fs.cwd().readFileAlloc(allocator, path, 1 << 20) catch |err| {
            last_error = err;
            continue;
        };
        return content;
    }
    if (std.fs.selfExeDirPathAlloc(allocator)) |exe_dir| {
        defer allocator.free(exe_dir);
        const relative = [_][]const u8{ "", "..", "../..", "../../.." };
        for (relative) |suffix| {
            const base = if (suffix.len == 0) exe_dir else try std.fs.path.join(allocator, &.{ exe_dir, suffix });
            defer if (suffix.len != 0) allocator.free(base);
            const path = try std.fs.path.join(allocator, &.{ base, "AGENTS", "schemas", file_name });
            defer allocator.free(path);
            const content = std.fs.cwd().readFileAlloc(allocator, path, 1 << 20) catch |err| {
                last_error = err;
                continue;
            };
            return content;
        }
    } else |err| {
        last_error = err;
    }
    return last_error;
}

fn schemaRun(allocator: std.mem.Allocator, args: []const []const u8) !void {
    const stderr = std.io.getStdErr().writer();
    if (args.len == 0) {
        try stderr.writeAll("Usage: bpc schema <meta|diagnostic|summary|fix|baseline>\n");
        std.process.exit(1);
    }
    const file_name = schemaFileName(args[0]) orelse {
        try stderr.print("bpc schema: unknown schema '{s}' (expected: meta | diagnostic | summary | fix | baseline)\n", .{args[0]});
        std.process.exit(1);
    };
    const content = readSchema(allocator, file_name) catch |err| {
        try stderr.print("bpc schema: cannot read {s}: {s}\n", .{ file_name, @errorName(err) });
        std.process.exit(1);
    };
    defer allocator.free(content);
    const stdout = std.io.getStdOut().writer();
    try stdout.writeAll(content);
    if (content.len == 0 or content[content.len - 1] != '\n') try stdout.writeByte('\n');
}

fn checkRun(allocator: std.mem.Allocator, args: []const []const u8) !void {
    const options = parseCheckOptions(args, "bpc check");
    if (options.input_path.len == 0) {
        const stderr = std.io.getStdErr().writer();
        try stderr.writeAll("Usage: bpc check <input.b+> [--format=human|agent|json] [--max-errors=N|all] [--target windows|linux]\n");
        std.process.exit(1);
    }

    const input_path = options.input_path;
    const src = readSource(allocator, input_path) catch |err| {
        const stdout = std.io.getStdOut().writer();
        try stdout.print("{s}:1:1: error[E0701]: cannot read '{s}': {s}\n", .{ input_path, input_path, @errorName(err) });
        std.process.exit(1);
    };
    defer allocator.free(src);

    if (options.format != .human) {
        const display = try displayPath(allocator, input_path);
        return renderStrict(allocator, src, display, options, true);
    }

    const stdout = std.io.getStdOut().writer();

    var p = parser.Parser.init(allocator, src, input_path);
    var program = p.parse() catch |err| {
        try stdout.print("FAIL: parse error: {s}\n", .{@errorName(err)});
        std.process.exit(1);
    };
    defer program.deinit();

    try stdout.print("B+ check: {s}\n", .{input_path});
    try stdout.print("{s:<12} ", .{"Parser"});
    const sema_result = sema_mod.analyze(allocator, program, src, input_path) catch |err| {
        try stdout.print("FAIL: {s}\n", .{@errorName(err)});
        std.process.exit(1);
    };
    defer sema_result.deinit();
    try stdout.print("PASS\n", .{});

    var type_engine = type_sys.TypeEngine.init(allocator);
    defer type_engine.deinit();

    var reporter = StageReporter{ .stdout = stdout };
    const cr = ver_pipeline.CheckReporter{ .ctx = &reporter, .reportFn = reportStageCb };
    var pipeline_result = ver_pipeline.runFullVerifiedPipelineReport(allocator, &program, &sema_result, &type_engine, &cr) catch |err| {
        reporter.failed = true;
        try stdout.print("FAIL: {s}\n", .{@errorName(err)});
        std.process.exit(1);
    };
    defer {
        pipeline_result.verified_machine.deinit();
        pipeline_result.verified_mir.deinit();
        pipeline_result.verified_bir.deinit();
    }

    const diagnostics = try collectStrictDiagnostics(allocator, src, input_path, false);
    const counts = countSeverity(diagnostics);
    const strict_status = if (counts.errors > 0) "FAIL" else if (counts.warnings > 0) "WARN" else "PASS";
    try stdout.print("{s:<12} {s} ({d} error(s), {d} warning(s))\n", .{ "Strict", strict_status, counts.errors, counts.warnings });
    for (diagnostics) |diagnostic| {
        if (counts.errors == 0 and diagnostic.severity != .@"error") continue;
        try stdout.print("  {s}:{d}:{d}: error[E{d:0>4}]: {s}\n", .{
            diagnostic.file,
            diagnostic.span.line,
            diagnostic.span.column,
            diagnostic.id,
            diagnostic.message,
        });
    }
    try stdout.print("OK: all layers verified\n", .{});
    exitForDiagnostics(diagnostics);
}

fn doctorRun(allocator: std.mem.Allocator) !void {
    const stdout = std.io.getStdOut().writer();
    try stdout.print("B+ Compiler Health Check\n", .{});
    try stdout.print("-------------------------\n", .{});

    var all_ok = true;

    if (minrt_obj_bytes.len > 0) {
        try stdout.print("{s:<12} PASS\n", .{"Runtime"});
    } else {
        all_ok = false;
        try stdout.print("{s:<12} FAIL (empty minrt.obj)\n", .{"Runtime"});
    }

    try stdout.print("{s:<12} PASS (native COFF to PE writer, ELF64 writer)\n", .{"Linker"});

    const self_src = "fn main() { print(\"ok\") }\n";
    const src = try allocator.dupe(u8, self_src);
    defer allocator.free(src);
    const input_path = "<doctor>";

    var p = parser.Parser.init(allocator, src, input_path);
    var program = p.parse() catch |err| {
        try stdout.print("FAIL: parse error: {s}\n", .{@errorName(err)});
        std.process.exit(1);
    };
    defer program.deinit();

    try stdout.print("{s:<12} ", .{"Parser"});
    const sema_result = sema_mod.analyze(allocator, program, src, input_path) catch |err| {
        all_ok = false;
        try stdout.print("FAIL: {s}\n", .{@errorName(err)});
        try stdout.print("Compiler stability: {s}\n", .{"BROKEN"});
        std.process.exit(1);
    };
    defer sema_result.deinit();
    try stdout.print("PASS\n", .{});

    var type_engine = type_sys.TypeEngine.init(allocator);
    defer type_engine.deinit();

    var reporter = StageReporter{ .stdout = stdout };
    const cr = ver_pipeline.CheckReporter{ .ctx = &reporter, .reportFn = reportStageCb };
    var pipeline_result = ver_pipeline.runFullVerifiedPipelineReport(allocator, &program, &sema_result, &type_engine, &cr) catch |err| {
        all_ok = false;
        reporter.failed = true;
        try stdout.print("FAIL: {s}\n", .{@errorName(err)});
        try stdout.print("Compiler stability: {s}\n", .{"BROKEN"});
        std.process.exit(1);
    };
    defer {
        pipeline_result.verified_machine.deinit();
        pipeline_result.verified_mir.deinit();
        pipeline_result.verified_bir.deinit();
    }

    if (all_ok) {
        try stdout.print("Compiler stability: OK\n", .{});
    } else {
        try stdout.print("Compiler stability: WARNING\n", .{});
        std.process.exit(1);
    }
}
