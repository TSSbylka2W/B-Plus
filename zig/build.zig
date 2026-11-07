const std = @import("std");

pub fn build(b: *std.Build) void {
    const target = b.standardTargetOptions(.{});
    const optimize = b.standardOptimizeOption(.{});

    // в”Ђв”Ђ Runtime object в”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђ
    // bpc embeds the Windows runtime object at compile time:
    //     @embedFile("runtime/minrt.obj")        (zig/src/main.zig)
    //     @embedFile("../../runtime/minrt.obj")  (zig/src/tools/test_runner)
    // minrt.obj is generated from minrt.c, so a clean checkout builds with no
    // manual steps. Run `zig build runtime` after editing minrt.c.
    const runtime_obj_rel = "src/runtime/minrt.obj";

    const rt_target = b.resolveTargetQuery(.{
        .cpu_arch = .x86_64,
        .os_tag = .windows,
        .abi = .gnu,
    });
    const rt_obj = b.addObject(.{
        .name = "minrt",
        .root_source_file = null,
        .target = rt_target,
        .optimize = .ReleaseSmall,
    });
    rt_obj.linkLibC();
    rt_obj.addCSourceFile(.{
        .file = b.path("src/runtime/minrt.c"),
        .flags = &.{ "-fno-stack-protector", "-D_CRT_SECURE_NO_WARNINGS" },
    });

    const update_rt = b.addUpdateSourceFiles();
    update_rt.addCopyFileToSource(rt_obj.getEmittedBin(), runtime_obj_rel);

    const runtime_step = b.step("runtime", "Generate src/runtime/minrt.obj from minrt.c");
    runtime_step.dependOn(&update_rt.step);

    // ── Linux runtime object ────────────────────────────────────────────────
    // Freestanding x86_64-linux object (syscalls only, no libc). Cross-compiled
    // on any host; embedded into bpc so `bpc --target linux` needs no tools.
    const linux_runtime_rel = "src/runtime/linuxrt.obj";
    const linux_target = b.resolveTargetQuery(.{
        .cpu_arch = .x86_64,
        .os_tag = .linux,
        .abi = .gnu,
    });
    const linux_rt_obj = b.addObject(.{
        .name = "linuxrt",
        .root_source_file = b.path("src/runtime/linuxrt.zig"),
        .target = linux_target,
        .optimize = .ReleaseSmall,
        .pic = false,
        .single_threaded = true,
        .strip = true,
    });
    const update_linux_rt = b.addUpdateSourceFiles();
    update_linux_rt.addCopyFileToSource(linux_rt_obj.getEmittedBin(), linux_runtime_rel);

    const linux_runtime_step = b.step("runtime-linux", "Generate src/runtime/linuxrt.obj from linuxrt.zig");
    linux_runtime_step.dependOn(&update_linux_rt.step);

    const linux_runtime_missing = blk: {
        std.fs.cwd().access(b.pathFromRoot(linux_runtime_rel), .{}) catch break :blk true;
        break :blk false;
    };

    const runtime_missing = blk: {
        std.fs.cwd().access(b.pathFromRoot(runtime_obj_rel), .{}) catch break :blk true;
        break :blk false;
    };

    // в”Ђв”Ђ Compiler в”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђ
    const exe = b.addExecutable(.{
        .name = "bpc",
        .root_source_file = b.path("src/main.zig"),
        .target = target,
        .optimize = optimize,
    });
    if (runtime_missing) exe.step.dependOn(&update_rt.step);
    if (linux_runtime_missing) exe.step.dependOn(&update_linux_rt.step);
    b.installArtifact(exe);

    const run_cmd = b.addRunArtifact(exe);
    run_cmd.step.dependOn(b.getInstallStep());

    const run_step = b.step("run", "Run bpc");
    run_step.dependOn(&run_cmd.step);

    // в”Ђв”Ђ Tests в”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђ
    const frontend_tests = b.addTest(.{
        .root_source_file = b.path("src/compiler/frontend/frontend_test.zig"),
        .target = target,
        .optimize = optimize,
    });
    const run_frontend_tests = b.addRunArtifact(frontend_tests);

    const diag_tests = b.addTest(.{
        .root_source_file = b.path("src/compiler/frontend/diag_test.zig"),
        .target = target,
        .optimize = optimize,
    });
    const run_diag_tests = b.addRunArtifact(diag_tests);

    const strict_tests = b.addTest(.{
        .root_source_file = b.path("src/compiler/frontend/strict_test.zig"),
        .target = target,
        .optimize = optimize,
    });
    const run_strict_tests = b.addRunArtifact(strict_tests);

    const test_step = b.step("test", "Run compiler unit tests");
    test_step.dependOn(&run_frontend_tests.step);
    test_step.dependOn(&run_diag_tests.step);
    test_step.dependOn(&run_strict_tests.step);
}
