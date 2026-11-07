//! Self-contained ELF64 x86_64 linker: ET_REL objects -> static ET_EXEC.
//!
//! This is the Linux counterpart of `linker/native.zig` (the PE writer). It
//! consumes the objects produced by bpc (`object/elf/elf.zig`) plus the
//! embedded Linux runtime object, resolves symbols, applies relocations and
//! writes a two-segment executable (R+X text/rodata, R+W data/bss). No libc,
//! no dynamic loader, no external linker: the result is a static ELF that the
//! kernel can exec directly.

const std = @import("std");

pub const Options = struct {
    entry: []const u8 = "bplus_start",
    image_base: u64 = 0x400000,
    verbose: bool = false,
};

const SHF_WRITE: u64 = 0x1;
const SHF_ALLOC: u64 = 0x2;
const SHF_EXECINSTR: u64 = 0x4;

const SHT_PROGBITS: u32 = 1;
const SHT_SYMTAB: u32 = 2;
const SHT_STRTAB: u32 = 3;
const SHT_RELA: u32 = 4;
const SHT_NOBITS: u32 = 8;

const SHN_UNDEF: u16 = 0;
const SHN_ABS: u16 = 0xfff1;

const R_X86_64_NONE: u32 = 0;
const R_X86_64_64: u32 = 1;
const R_X86_64_PC32: u32 = 2;
const R_X86_64_PLT32: u32 = 4;
const R_X86_64_GOTPCREL: u32 = 9;
const R_X86_64_32: u32 = 10;
const R_X86_64_32S: u32 = 11;
const R_X86_64_PC64: u32 = 24;
const R_X86_64_GOTPCRELX: u32 = 41;
const R_X86_64_REX_GOTPCRELX: u32 = 42;

const Kind = enum { skip, text, rodata, data, bss };

const Section = struct {
    name_off: u32 = 0,
    name: []const u8 = "",
    sh_type: u32,
    flags: u64,
    link: u32,
    info: u32,
    entsize: u64,
    file_off: u64,
    raw: []const u8,
    raw_size: u64,
    addralign: u64,
    kind: Kind = .skip,
    out_off: u64 = 0,
    addr: u64 = 0,
    index: usize = 0,
};

const Symbol = struct {
    name: []const u8,
    info: u8,
    shndx: u16,
    value: u64,
    obj: usize,
    index: usize,
};

const Object = struct {
    sections: []Section,
    symbols: []Symbol,
};

pub const LinkError = error{
    TruncatedElf,
    NotElf64,
    NotRelocatable,
    MissingEntry,
    UnresolvedSymbol,
    UnsupportedRelocation,
    DuplicateSymbol,
    TooLarge,
};

fn rd16(b: []const u8, off: usize) u16 {
    return std.mem.readInt(u16, b[off..][0..2], .little);
}
fn rd32(b: []const u8, off: usize) u32 {
    return std.mem.readInt(u32, b[off..][0..4], .little);
}
fn rd64(b: []const u8, off: usize) u64 {
    return std.mem.readInt(u64, b[off..][0..8], .little);
}
fn wr16(b: []u8, off: usize, v: u16) void {
    std.mem.writeInt(u16, b[off..][0..2], v, .little);
}
fn wr32(b: []u8, off: usize, v: u32) void {
    std.mem.writeInt(u32, b[off..][0..4], v, .little);
}
fn wr64(b: []u8, off: usize, v: u64) void {
    std.mem.writeInt(u64, b[off..][0..8], v, .little);
}
fn alignUp(v: u64, a: u64) u64 {
    if (a <= 1) return v;
    return (v + a - 1) / a * a;
}

fn cstr(tab: []const u8, off: u32) []const u8 {
    if (off >= tab.len) return "";
    var end = off;
    while (end < tab.len and tab[end] != 0) : (end += 1) {}
    return tab[off..end];
}

fn isGotReloc(typ: u32) bool {
    return typ == R_X86_64_GOTPCREL or typ == R_X86_64_GOTPCRELX or typ == R_X86_64_REX_GOTPCRELX;
}

fn parseObject(allocator: std.mem.Allocator, bytes: []const u8, obj_idx: usize) !Object {
    if (bytes.len < 64) return LinkError.TruncatedElf;
    if (bytes[0] != 0x7F or bytes[1] != 'E' or bytes[2] != 'L' or bytes[3] != 'F') return LinkError.NotElf64;
    if (bytes[4] != 2 or bytes[5] != 1) return LinkError.NotElf64;
    if (rd16(bytes, 16) != 1) return LinkError.NotRelocatable; // ET_REL

    const shoff = rd64(bytes, 40);
    const shentsize = rd16(bytes, 58);
    const shnum = rd16(bytes, 60);
    const shstrndx = rd16(bytes, 62);
    if (shentsize < 64 or shnum == 0) return LinkError.NotRelocatable;

    const sections = try allocator.alloc(Section, shnum);
    for (0..shnum) |i| {
        const o: usize = @intCast(shoff + @as(u64, @intCast(i)) * shentsize);
        if (o + 64 > bytes.len) return LinkError.TruncatedElf;
        const name_off = rd32(bytes, o);
        const sh_type = rd32(bytes, o + 4);
        const flags = rd64(bytes, o + 8);
        const off = rd64(bytes, o + 24);
        const size = rd64(bytes, o + 32);
        const link = rd32(bytes, o + 40);
        const info = rd32(bytes, o + 44);
        const addralign = rd64(bytes, o + 48);
        const entsize = rd64(bytes, o + 56);

        var raw: []const u8 = &.{};
        if (sh_type != SHT_NOBITS and size > 0) {
            if (off + size > bytes.len) return LinkError.TruncatedElf;
            raw = bytes[@intCast(off)..@intCast(off + size)];
        }
        sections[i] = .{
            .name_off = name_off,
            .sh_type = sh_type,
            .flags = flags,
            .link = link,
            .info = info,
            .entsize = entsize,
            .file_off = off,
            .raw = raw,
            .raw_size = size,
            .addralign = addralign,
            .index = i,
        };
    }

    // Section names + classification
    if (shstrndx < sections.len) {
        const strtab = sections[shstrndx].raw;
        for (sections) |*s| {
            s.name = cstr(strtab, s.name_off);
            if (s.sh_type == SHT_NOBITS) {
                s.kind = if (s.flags & SHF_ALLOC != 0) .bss else .skip;
            } else if (s.flags & SHF_ALLOC == 0 or s.sh_type == SHT_RELA or s.sh_type == SHT_SYMTAB or s.sh_type == SHT_STRTAB) {
                s.kind = .skip;
            } else if (s.flags & SHF_EXECINSTR != 0) {
                s.kind = .text;
            } else if (s.flags & SHF_WRITE != 0) {
                s.kind = .data;
            } else {
                s.kind = .rodata;
            }
            // Exception tables are not needed for a static image without unwind.
            if (std.mem.startsWith(u8, s.name, ".eh_frame") or
                std.mem.startsWith(u8, s.name, ".note") or
                std.mem.eql(u8, s.name, ".comment"))
            {
                s.kind = .skip;
            }
        }
    }

    // Symbols (from all SHT_SYMTAB sections; usually exactly one)
    var symbols = std.ArrayList(Symbol).init(allocator);
    for (sections) |s| {
        if (s.sh_type != SHT_SYMTAB) continue;
        if (s.link >= sections.len) continue;
        const strtab = sections[s.link].raw;
        const count = s.raw_size / 24;
        var i: usize = 0;
        while (i < count) : (i += 1) {
            const o: usize = @intCast(s.file_off + i * 24);
            if (o + 24 > bytes.len) return LinkError.TruncatedElf;
            const st_name = rd32(bytes, o);
            const info = bytes[o + 4];
            const shndx = rd16(bytes, o + 6);
            const value = rd64(bytes, o + 8);
            try symbols.append(.{
                .name = cstr(strtab, st_name),
                .info = info,
                .shndx = shndx,
                .value = value,
                .obj = obj_idx,
                .index = i,
            });
        }
    }

    return .{ .sections = sections, .symbols = try symbols.toOwnedSlice() };
}

const SymRef = struct { obj: usize, index: usize };

fn resolveSym(objects: []Object, globals: *std.StringHashMap(SymRef), oi: usize, sym: Symbol) !u64 {
    if (sym.shndx == SHN_UNDEF) {
        const ref = globals.get(sym.name) orelse return LinkError.UnresolvedSymbol;
        if (ref.obj == oi and ref.index == sym.index) return LinkError.UnresolvedSymbol;
        return resolveSym(objects, globals, ref.obj, objects[ref.obj].symbols[ref.index]);
    }
    if (sym.shndx == SHN_ABS or sym.shndx >= 0xff00) return sym.value;
    if (sym.shndx >= objects[oi].sections.len) return LinkError.UnresolvedSymbol;
    const sec = objects[oi].sections[sym.shndx];
    if (sec.kind == .skip) return sym.value;
    return sec.addr + sym.value;
}

pub fn linkObjects(
    allocator: std.mem.Allocator,
    object_bytes: []const []const u8,
    opts: Options,
) ![]u8 {
    const objects = try allocator.alloc(Object, object_bytes.len);
    for (object_bytes, 0..) |bytes, i| {
        objects[i] = try parseObject(allocator, bytes, i);
    }

    // в”Ђв”Ђ GOT symbols (needed before layout so the GOT can be sized) в”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђ
    var got_refs = std.StringHashMap(void).init(allocator);
    defer got_refs.deinit();
    for (objects) |obj| {
        for (obj.sections) |s| {
            if (s.sh_type != SHT_RELA or s.info >= obj.sections.len) continue;
            if (obj.sections[s.info].kind == .skip) continue;
            const count = s.raw_size / 24;
            var i: usize = 0;
            while (i < count) : (i += 1) {
                const info = rd64(s.raw, @intCast(i * 24 + 8));
                if (!isGotReloc(@truncate(info & 0xffffffff))) continue;
                const sym_idx = info >> 32;
                if (sym_idx < obj.symbols.len) {
                    const sym = obj.symbols[@intCast(sym_idx)];
                    if (sym.name.len > 0) try got_refs.put(sym.name, {});
                }
            }
        }
    }

    // в”Ђв”Ђ Section layout (per kind) в”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђ
    var text_size: u64 = 0;
    var rodata_size: u64 = 0;
    var data_size: u64 = 0;
    var bss_size: u64 = 0;

    for (objects) |*obj| {
        for (obj.sections) |*s| {
            switch (s.kind) {
                .text => {
                    text_size = alignUp(text_size, @max(s.addralign, 1));
                    s.out_off = text_size;
                    text_size += s.raw_size;
                },
                .rodata => {
                    rodata_size = alignUp(rodata_size, @max(s.addralign, 1));
                    s.out_off = rodata_size;
                    rodata_size += s.raw_size;
                },
                .data => {
                    data_size = alignUp(data_size, @max(s.addralign, 1));
                    s.out_off = data_size;
                    data_size += s.raw_size;
                },
                .bss => {
                    bss_size = alignUp(bss_size, @max(s.addralign, 1));
                    s.out_off = bss_size;
                    bss_size += s.raw_size;
                },
                .skip => {},
            }
        }
    }

    const got_off = alignUp(data_size, 16);
    const got_count = got_refs.count();
    const got_size: u64 = @as(u64, @intCast(got_count)) * 8;
    const bss_off = alignUp(got_off + got_size, 16);

    // в”Ђв”Ђ Addresses в”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђ
    const text_file: u64 = 0x1000;
    const text_addr = opts.image_base + text_file;
    const rodata_file = alignUp(text_file + text_size, 16);
    const rodata_addr = opts.image_base + rodata_file;
    const data_file = alignUp(rodata_file + rodata_size, 0x1000);
    const data_addr = opts.image_base + data_file;
    const bss_addr = data_addr + bss_off;

    for (objects) |*obj| {
        for (obj.sections) |*s| {
            s.addr = switch (s.kind) {
                .text => text_addr + s.out_off,
                .rodata => rodata_addr + s.out_off,
                .data => data_addr + s.out_off,
                .bss => bss_addr + s.out_off,
                .skip => 0,
            };
        }
    }

    // в”Ђв”Ђ Global symbol table в”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђ
    var globals = std.StringHashMap(SymRef).init(allocator);
    defer globals.deinit();
    for (objects, 0..) |obj, oi| {
        for (obj.symbols, 0..) |sym, si| {
            if (sym.shndx == SHN_UNDEF or sym.name.len == 0) continue;
            const bind = sym.info >> 4;
            if (bind != 1 and bind != 2) continue; // GLOBAL / WEAK
            if (!globals.contains(sym.name)) try globals.put(sym.name, .{ .obj = oi, .index = si });
        }
    }

    // в”Ђв”Ђ GOT slots в”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђ
    var got_slot = std.StringHashMap(u64).init(allocator);
    defer got_slot.deinit();
    {
        var it = got_refs.keyIterator();
        var idx: u64 = 0;
        while (it.next()) |name| {
            try got_slot.put(name.*, data_addr + got_off + idx * 8);
            idx += 1;
        }
    }

    // в”Ђв”Ђ Entry point в”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђ
    const entry_ref = globals.get(opts.entry) orelse {
        if (opts.verbose) {
            std.debug.print("elf: entry '{s}' not found; globals:\n", .{opts.entry});
            var it = globals.keyIterator();
            while (it.next()) |k| std.debug.print("  {s}\n", .{k.*});
            for (objects, 0..) |o, oi| std.debug.print("  obj{d}: {d} syms, {d} sections\n", .{ oi, o.symbols.len, o.sections.len });
        }
        return LinkError.MissingEntry;
    };
    const entry_addr = try resolveSym(objects, &globals, entry_ref.obj, objects[entry_ref.obj].symbols[entry_ref.index]);

    // в”Ђв”Ђ Output image в”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђ
    const rw_file_size = got_off + got_size;
    const has_data = rw_file_size > 0 or bss_size > 0;
    const total = @max(data_file + rw_file_size, rodata_file + rodata_size);
    const out = try allocator.alloc(u8, @intCast(@max(total, 64 + 2 * 56)));
    @memset(out, 0);

    // ELF header
    out[0] = 0x7F;
    out[1] = 'E';
    out[2] = 'L';
    out[3] = 'F';
    out[4] = 2;
    out[5] = 1;
    out[6] = 1;
    wr16(out, 16, 2); // ET_EXEC
    wr16(out, 18, 62); // EM_X86_64
    wr32(out, 20, 1);
    wr64(out, 24, entry_addr);
    wr64(out, 32, 64); // e_phoff
    wr64(out, 40, 0); // e_shoff
    wr32(out, 48, 0);
    wr16(out, 52, 64);
    wr16(out, 54, 56);
    wr16(out, 56, if (has_data) 2 else 1);
    wr16(out, 58, 0);
    wr16(out, 60, 0);
    wr16(out, 62, 0);

    // PT_LOAD 1: text + rodata, R|X
    const ph1: usize = 64;
    wr32(out, ph1 + 0, 1);
    wr32(out, ph1 + 4, 0x5);
    wr64(out, ph1 + 8, text_file);
    wr64(out, ph1 + 16, text_addr);
    wr64(out, ph1 + 24, text_addr);
    wr64(out, ph1 + 32, rodata_file + rodata_size - text_file);
    wr64(out, ph1 + 40, rodata_file + rodata_size - text_file);
    wr64(out, ph1 + 48, 0x1000);

    // PT_LOAD 2: data + got + bss, R|W
    if (has_data) {
        const ph2: usize = 64 + 56;
        wr32(out, ph2 + 0, 1);
        wr32(out, ph2 + 4, 0x6);
        wr64(out, ph2 + 8, data_file);
        wr64(out, ph2 + 16, data_addr);
        wr64(out, ph2 + 24, data_addr);
        wr64(out, ph2 + 32, rw_file_size);
        wr64(out, ph2 + 40, bss_off + bss_size);
        wr64(out, ph2 + 48, 0x1000);
    }

    // Section contents
    for (objects) |obj| {
        for (obj.sections) |s| {
            if (s.kind == .skip or s.kind == .bss or s.raw.len == 0) continue;
            const dst: u64 = switch (s.kind) {
                .text => text_file + s.out_off,
                .rodata => rodata_file + s.out_off,
                .data => data_file + s.out_off,
                else => unreachable,
            };
            @memcpy(out[@intCast(dst)..][0..s.raw.len], s.raw);
        }
    }

    // GOT contents
    {
        var it = got_slot.iterator();
        while (it.next()) |e| {
            const ref = globals.get(e.key_ptr.*) orelse return LinkError.UnresolvedSymbol;
            const target = try resolveSym(objects, &globals, ref.obj, objects[ref.obj].symbols[ref.index]);
            const off: usize = @intCast(e.value_ptr.* - opts.image_base);
            wr64(out, off, target);
        }
    }

    // в”Ђв”Ђ Relocations в”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђ
    for (objects) |obj| {
        for (obj.sections) |s| {
            if (s.sh_type != SHT_RELA or s.info >= obj.sections.len) continue;
            const target = obj.sections[s.info];
            if (target.kind == .skip) continue;
            const target_file: u64 = switch (target.kind) {
                .text => text_file + target.out_off,
                .rodata => rodata_file + target.out_off,
                .data => data_file + target.out_off,
                .bss => data_file + target.out_off,
                .skip => continue,
            };

            const count = s.raw_size / 24;
            var i: usize = 0;
            while (i < count) : (i += 1) {
                const o: usize = @intCast(i * 24);
                const r_offset = rd64(s.raw, o);
                const info = rd64(s.raw, o + 8);
                const addend = @as(i64, @bitCast(rd64(s.raw, o + 16)));
                const typ: u32 = @truncate(info & 0xffffffff);
                const sym_idx = info >> 32;

                if (typ == R_X86_64_NONE) continue;
                if (sym_idx >= obj.symbols.len) return LinkError.UnresolvedSymbol;
                const sym = obj.symbols[@intCast(sym_idx)];

                const file_pos: usize = @intCast(target_file + r_offset);
                const P: i64 = @intCast(target.addr + r_offset);

                switch (typ) {
                    R_X86_64_64 => {
                        if (file_pos + 8 > out.len) return LinkError.TruncatedElf;
                        const S = try resolveSym(objects, &globals, sym.obj, sym);
                        const v = @as(i64, @bitCast(S)) + addend;
                        wr64(out, file_pos, @bitCast(v));
                    },
                    R_X86_64_PC32, R_X86_64_PLT32 => {
                        if (file_pos + 4 > out.len) return LinkError.TruncatedElf;
                        const S = try resolveSym(objects, &globals, sym.obj, sym);
                        const disp = @as(i64, @bitCast(S)) + addend - P;
                        wr32(out, file_pos, @truncate(@as(u64, @bitCast(disp))));
                    },
                    R_X86_64_32, R_X86_64_32S => {
                        if (file_pos + 4 > out.len) return LinkError.TruncatedElf;
                        const S = try resolveSym(objects, &globals, sym.obj, sym);
                        const v = @as(i64, @bitCast(S)) + addend;
                        wr32(out, file_pos, @truncate(@as(u64, @bitCast(v))));
                    },
                    R_X86_64_PC64 => {
                        if (file_pos + 8 > out.len) return LinkError.TruncatedElf;
                        const S = try resolveSym(objects, &globals, sym.obj, sym);
                        wr64(out, file_pos, @bitCast(@as(i64, @bitCast(S)) + addend - P));
                    },
                    R_X86_64_GOTPCREL, R_X86_64_GOTPCRELX, R_X86_64_REX_GOTPCRELX => {
                        if (file_pos + 4 > out.len) return LinkError.TruncatedElf;
                        const slot = got_slot.get(sym.name) orelse return LinkError.UnresolvedSymbol;
                        const disp = @as(i64, @bitCast(slot)) + addend - P;
                        wr32(out, file_pos, @truncate(@as(u64, @bitCast(disp))));
                    },
                    else => {
                        if (opts.verbose) {
                            std.debug.print("elf: unsupported relocation {d} for symbol '{s}' (obj {d})\n", .{ typ, sym.name, sym.obj });
                        }
                        return LinkError.UnsupportedRelocation;
                    },
                }
            }
        }
    }

    return out;
}

fn readObject(allocator: std.mem.Allocator, path: []const u8) ![]u8 {
    return std.fs.cwd().readFileAlloc(allocator, path, 512 * 1024 * 1024);
}

pub fn linkFiles(
    allocator: std.mem.Allocator,
    paths: []const []const u8,
    output_path: []const u8,
    opts: Options,
) !void {
    const bufs = try allocator.alloc([]u8, paths.len);
    defer {
        for (bufs) |b| allocator.free(b);
        allocator.free(bufs);
    }
    for (paths, 0..) |p, i| bufs[i] = try readObject(allocator, p);

    const slices = try allocator.alloc([]const u8, bufs.len);
    defer allocator.free(slices);
    for (bufs, 0..) |b, i| slices[i] = b;

    const image = try linkObjects(allocator, slices, opts);
    defer allocator.free(image);
    try std.fs.cwd().writeFile(.{ .sub_path = output_path, .data = image });
}
