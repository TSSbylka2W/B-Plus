//! Freestanding Linux x86_64 runtime for B+ вЂ” raw syscalls, no libc.
//!
//! The B+ x64 backend emits Win64-style calls (args in rcx/rdx/r8/r9) on every
//! platform, so every exported entry point here uses `callconv(.Win64)`.
//! Nothing in this file depends on libc; the only external interface is the
//! Linux syscall instruction.

const SYS_read: usize = 0;
const SYS_write: usize = 1;
const SYS_mmap: usize = 9;
const SYS_exit: usize = 60;

const PROT_READ: usize = 0x1;
const PROT_WRITE: usize = 0x2;
const MAP_PRIVATE: usize = 0x02;
const MAP_ANONYMOUS: usize = 0x20;

fn sys1(n: usize, a: usize) usize {
    return asm volatile ("syscall"
        : [ret] "={rax}" (-> usize),
        : [n] "{rax}" (n),
          [a] "{rdi}" (a),
        : "rcx", "r11", "memory"
    );
}

fn sys3(n: usize, a: usize, b: usize, c: usize) usize {
    return asm volatile ("syscall"
        : [ret] "={rax}" (-> usize),
        : [n] "{rax}" (n),
          [a] "{rdi}" (a),
          [b] "{rsi}" (b),
          [c] "{rdx}" (c),
        : "rcx", "r11", "memory"
    );
}

fn sys6(n: usize, a: usize, b: usize, c: usize, d: usize, e: usize, f: usize) usize {
    return asm volatile ("syscall"
        : [ret] "={rax}" (-> usize),
        : [n] "{rax}" (n),
          [a] "{rdi}" (a),
          [b] "{rsi}" (b),
          [c] "{rdx}" (c),
          [d] "{r10}" (d),
          [e] "{r8}" (e),
          [f] "{r9}" (f),
        : "rcx", "r11", "memory"
    );
}

fn writeAll(fd: usize, bytes: []const u8) void {
    var off: usize = 0;
    while (off < bytes.len) {
        const n = sys3(SYS_write, fd, @intFromPtr(bytes.ptr + off), bytes.len - off);
        if (n == 0 or n > bytes.len - off) return;
        off += n;
    }
}

fn cstrLen(ptr: [*:0]const u8) usize {
    var i: usize = 0;
    while (ptr[i] != 0) : (i += 1) {}
    return i;
}

fn exitNow(code: usize) noreturn {
    _ = sys1(SYS_exit, code);
    unreachable;
}

// в”Ђв”Ђ Integer formatting в”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђ

fn formatI64(buf: []u8, value: i64) usize {
    var i: usize = 0;
    var v = value;
    var negative = false;
    if (v < 0) {
        negative = true;
        // Avoid overflow for i64 min by working on the unsigned magnitude.
        v = v +% 1;
    }
    var mag: u64 = if (negative) @as(u64, @bitCast(-(v))) + 1 else @bitCast(v);
    var digits: [20]u8 = undefined;
    var d: usize = 0;
    if (mag == 0) {
        digits[0] = '0';
        d = 1;
    } else {
        while (mag > 0) {
            digits[d] = @intCast('0' + mag % 10);
            d += 1;
            mag /= 10;
        }
    }
    if (negative) {
        buf[i] = '-';
        i += 1;
    }
    while (d > 0) {
        d -= 1;
        buf[i] = digits[d];
        i += 1;
    }
    return i;
}

// в”Ђв”Ђ Float formatting (6 decimal places, no libc) в”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђ

fn formatF64(buf: []u8, value: f64) usize {
    var i: usize = 0;
    var v = value;
    if (v != v) {
        const nan = "nan";
        @memcpy(buf[0..3], nan);
        return 3;
    }
    if (v < 0) {
        buf[i] = '-';
        i += 1;
        v = -v;
    }
    if (v > 1.0e18) {
        const inf = "inf";
        @memcpy(buf[i..][0..3], inf);
        return i + 3;
    }
    const whole: i64 = @intFromFloat(v);
    var frac = v - @as(f64, @floatFromInt(whole));

    i += formatI64(buf[i..], whole);
    if (frac > 0.000001) {
        buf[i] = '.';
        i += 1;
        var d: usize = 0;
        while (d < 6 and frac > 0.000001) : (d += 1) {
            frac *= 10.0;
            const digit: u8 = @intFromFloat(frac);
            buf[i] = '0' + digit;
            i += 1;
            frac -= @as(f64, @floatFromInt(digit));
        }
    }
    return i;
}

// в”Ђв”Ђ Exported runtime API (Win64 calling convention) в”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђ

pub export fn print_i64(val: i64) callconv(.Win64) void {
    @setRuntimeSafety(false);
    var buf: [64]u8 = undefined;
    const n = formatI64(&buf, val);
    buf[n] = '\n';
    writeAll(1, buf[0 .. n + 1]);
}

pub export fn print_f64(val: f64) callconv(.Win64) void {
    @setRuntimeSafety(false);
    var buf: [128]u8 = undefined;
    const n = formatF64(&buf, val);
    buf[n] = '\n';
    writeAll(1, buf[0 .. n + 1]);
}

pub export fn print_str(ptr: i64) callconv(.Win64) void {
    if (ptr == 0) return;
    const s: [*:0]const u8 = @ptrFromInt(@as(usize, @bitCast(ptr)));
    const len = cstrLen(s);
    if (len == 0) return;
    writeAll(1, s[0..len]);
    writeAll(1, "\n");
}

pub export fn read_i64() callconv(.Win64) i64 {
    @setRuntimeSafety(false);
    var buf: [64]u8 = undefined;
    var len: usize = 0;
    while (len < buf.len) {
        const n = sys3(SYS_read, 0, @intFromPtr(&buf[len]), 1);
        if (n == 0 or n > 1) break;
        if (buf[len] == '\n') break;
        if (buf[len] != '\r') len += 1;
    }
    var i: usize = 0;
    while (i < len and (buf[i] == ' ' or buf[i] == '\t')) : (i += 1) {}
    var negative = false;
    if (i < len and (buf[i] == '-' or buf[i] == '+')) {
        negative = buf[i] == '-';
        i += 1;
    }
    var value: i64 = 0;
    while (i < len and buf[i] >= '0' and buf[i] <= '9') : (i += 1) {
        value = value *% 10 +% @as(i64, buf[i] - '0');
    }
    return if (negative) -value else value;
}

pub export fn bplus_exit(code: i64) callconv(.Win64) noreturn {
    exitNow(@intCast(@as(u64, @bitCast(code)) & 0xff));
}

pub export fn bplus_malloc(size: i64) callconv(.Win64) i64 {
    if (size <= 0) return 0;
    const len: usize = @intCast(size);
    const p = sys6(
        SYS_mmap,
        0,
        len,
        PROT_READ | PROT_WRITE,
        MAP_PRIVATE | MAP_ANONYMOUS,
        @as(usize, @bitCast(@as(isize, -1))),
        0,
    );
    if (p > ~@as(usize, 0) - 4096) return 0;
    return @intCast(p);
}

pub export fn bplus_free(_: i64) callconv(.Win64) void {}

pub export fn bpc_read_line(buf_ptr: i64, buf_size: i64) callconv(.Win64) i64 {
    if (buf_ptr == 0 or buf_size <= 0) return 0;
    const buf: [*]u8 = @ptrFromInt(@as(usize, @bitCast(buf_ptr)));
    const cap: usize = @intCast(buf_size);
    var len: usize = 0;
    while (len + 1 < cap) {
        const n = sys3(SYS_read, 0, @intFromPtr(buf + len), 1);
        if (n == 0 or n > 1) break;
        if (buf[len] == '\n') break;
        if (buf[len] != '\r') len += 1;
    }
    buf[len] = 0;
    return @intCast(len);
}

pub export fn bpc_str_equal(a_ptr: i64, b_ptr: i64) callconv(.Win64) i64 {
    if (a_ptr == 0 or b_ptr == 0) return if (a_ptr == b_ptr) 1 else 0;
    const a: [*:0]const u8 = @ptrFromInt(@as(usize, @bitCast(a_ptr)));
    const b: [*:0]const u8 = @ptrFromInt(@as(usize, @bitCast(b_ptr)));
    var i: usize = 0;
    while (a[i] == b[i]) : (i += 1) {
        if (a[i] == 0) return 1;
    }
    return 0;
}

// в”Ђв”Ђ Process entry point в”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђ

extern fn main() callconv(.Win64) i32;

pub export fn bplus_start() callconv(.Win64) noreturn {
    const code = main();
    exitNow(@intCast(@as(u32, @bitCast(code)) & 0xff));
}
