const std = @import("std");
const mir = @import("../../mir/mir.zig");
const mir_x64 = @import("../../mir/mir_x64.zig");

pub const ElfResult = struct {
    bytes: std.ArrayList(u8),
};

const SymInfo = struct {
    name: []const u8,
    offset: u64,
    defined: bool,
};

pub fn emitElf(mfuncs: []const mir.MFunction) !ElfResult {
    if (mfuncs.len == 0) return error.NoFunctions;
    const allocator = mfuncs[0].allocator;

    var emit = try mir_x64.emitCode(mfuncs);
    defer emit.code.deinit();
    defer emit.name_to_offset.deinit();
    defer emit.call_fixups.deinit();
    defer emit.func_starts.deinit();

    var symbols = std.ArrayList(SymInfo).init(allocator);
    defer symbols.deinit();
    var sym_map = std.StringHashMap(u32).init(allocator);
    defer sym_map.deinit();

    for (emit.func_starts.items, 0..) |offset, i| {
        const name = mfuncs[i].name;
        try sym_map.put(name, @intCast(symbols.items.len));
        try symbols.append(.{ .name = name, .offset = offset, .defined = true });
    }

    {
        var iter = emit.name_to_offset.iterator();
        while (iter.next()) |entry| {
            const name = entry.key_ptr.*;
            const offset = entry.value_ptr.*;
            if (sym_map.contains(name)) continue;
            const is_func_start = for (emit.func_starts.items) |fs| {
                if (fs == offset) break true;
            } else false;
            if (is_func_start) continue;
            try sym_map.put(name, @intCast(symbols.items.len));
            try symbols.append(.{ .name = name, .offset = offset, .defined = true });
        }
    }

    const Reloc = struct { offset: u64, sym: u32 };
    var relocs = std.ArrayList(Reloc).init(allocator);
    defer relocs.deinit();

    for (emit.call_fixups.items) |cf| {
        const idx = sym_map.get(cf.name) orelse blk: {
            const i: u32 = @intCast(symbols.items.len);
            try sym_map.put(cf.name, i);
            try symbols.append(.{ .name = cf.name, .offset = 0, .defined = false });
            break :blk i;
        };
        try relocs.append(.{ .offset = @intCast(cf.disp_pos), .sym = idx + 1 });
    }

    const text = emit.code.items;
    const text_size = text.len;

    const ehdr_size: u64 = 64;
    const text_off: u64 = std.mem.alignForward(u64, ehdr_size, 16);
    const rela_off: u64 = std.mem.alignForward(u64, text_off + text_size, 8);
    const rela_size: u64 = @as(u64, @intCast(relocs.items.len)) * 24;

    const sym_count: u64 = @as(u64, @intCast(symbols.items.len)) + 1;
    const symtab_off: u64 = rela_off + rela_size;
    const symtab_size: u64 = sym_count * 24;

    var strtab = std.ArrayList(u8).init(allocator);
    defer strtab.deinit();
    try strtab.append(0);
    var name_offs = std.ArrayList(u32).init(allocator);
    defer name_offs.deinit();
    for (symbols.items) |s| {
        try name_offs.append(@intCast(strtab.items.len));
        try strtab.appendSlice(s.name);
        try strtab.append(0);
    }

    const strtab_off: u64 = symtab_off + symtab_size;
    const strtab_size: u64 = strtab.items.len;

    const shstr = "\x00.text\x00.rela.text\x00.symtab\x00.strtab\x00.shstrtab\x00";
    const shstrtab_off: u64 = strtab_off + strtab_size;
    const shstrtab_size: u64 = shstr.len;
    const shoff: u64 = std.mem.alignForward(u64, shstrtab_off + shstrtab_size, 8);

    var out = std.ArrayList(u8).init(allocator);
    errdefer out.deinit();
    try out.appendNTimes(0, @intCast(shoff + 6 * 64));
    const buf = out.items;

    buf[0] = 0x7F;
    buf[1] = 'E';
    buf[2] = 'L';
    buf[3] = 'F';
    buf[4] = 2;
    buf[5] = 1;
    buf[6] = 1;
    put16(buf, 16, 1);
    put16(buf, 18, 62);
    put32(buf, 20, 1);
    put64(buf, 24, 0);
    put64(buf, 32, 0);
    put64(buf, 40, shoff);
    put32(buf, 48, 0);
    put16(buf, 52, 64);
    put16(buf, 54, 0);
    put16(buf, 56, 0);
    put16(buf, 58, 64);
    put16(buf, 60, 6);
    put16(buf, 62, 5);

    @memcpy(buf[@intCast(text_off)..][0..text.len], text);

    for (relocs.items, 0..) |r, i| {
        const off: usize = @intCast(rela_off + @as(u64, @intCast(i)) * 24);
        put64(buf, off, r.offset);

        put64(buf, off + 8, (@as(u64, r.sym) << 32) | 2);

        put64(buf, off + 16, @bitCast(@as(i64, -4)));
    }

    {
        const base: usize = @intCast(symtab_off);

        for (symbols.items, 0..) |s, i| {
            const off = base + (i + 1) * 24;
            put32(buf, off, name_offs.items[i]);

            buf[off + 4] = (1 << 4) | 2;
            buf[off + 5] = 0;
            put16(buf, off + 6, if (s.defined) 1 else 0);
            put64(buf, off + 8, s.offset);
            put64(buf, off + 16, 0);
        }
    }

    @memcpy(buf[@intCast(strtab_off)..][0..strtab.items.len], strtab.items);
    @memcpy(buf[@intCast(shstrtab_off)..][0..shstr.len], shstr);

    const sh = @as(usize, @intCast(shoff));

    writeShdr(buf, sh + 0, .{ .name = 0, .type = 0, .flags = 0, .off = 0, .size = 0, .link = 0, .info = 0, .alignment = 0, .entsize = 0 });

    writeShdr(buf, sh + 64, .{ .name = 1, .type = 1, .flags = 0x6, .off = text_off, .size = text_size, .link = 0, .info = 0, .alignment = 16, .entsize = 0 });

    writeShdr(buf, sh + 128, .{ .name = 7, .type = 4, .flags = 0, .off = rela_off, .size = rela_size, .link = 3, .info = 1, .alignment = 8, .entsize = 24 });

    writeShdr(buf, sh + 192, .{ .name = 18, .type = 2, .flags = 0, .off = symtab_off, .size = symtab_size, .link = 4, .info = 1, .alignment = 8, .entsize = 24 });

    writeShdr(buf, sh + 256, .{ .name = 26, .type = 3, .flags = 0, .off = strtab_off, .size = strtab_size, .link = 0, .info = 0, .alignment = 1, .entsize = 0 });

    writeShdr(buf, sh + 320, .{ .name = 34, .type = 3, .flags = 0, .off = shstrtab_off, .size = shstrtab_size, .link = 0, .info = 0, .alignment = 1, .entsize = 0 });

    return .{ .bytes = out };
}

const ShdrArgs = struct {
    name: u32,
    type: u32,
    flags: u64,
    off: u64,
    size: u64,
    link: u32,
    info: u32,
    alignment: u64,
    entsize: u64,
};

fn writeShdr(buf: []u8, off: usize, a: ShdrArgs) void {
    put32(buf, off + 0, a.name);
    put32(buf, off + 4, a.type);
    put64(buf, off + 8, a.flags);
    put64(buf, off + 16, 0);
    put64(buf, off + 24, a.off);
    put64(buf, off + 32, a.size);
    put32(buf, off + 40, a.link);
    put32(buf, off + 44, a.info);
    put64(buf, off + 48, a.alignment);
    put64(buf, off + 56, a.entsize);
}

fn put16(b: []u8, off: usize, v: u16) void {
    std.mem.writeInt(u16, b[off..][0..2], v, .little);
}
fn put32(b: []u8, off: usize, v: u32) void {
    std.mem.writeInt(u32, b[off..][0..4], v, .little);
}
fn put64(b: []u8, off: usize, v: u64) void {
    std.mem.writeInt(u64, b[off..][0..8], v, .little);
}
