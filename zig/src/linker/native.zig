//! Self-contained linker: COFF objects -> PE32+ image.
//!
//! This is the "no external toolchain" path: bpc links its own output with the
//! embedded runtime object using nothing but this file. It supports the subset
//! of COFF that bpc emits and that the runtime object uses:
//!
//!   * sections: .text / .rdata / .data / .bss / .xdata / .pdata
//!   * relocations: ADDR64, ADDR32, ADDR32NB, REL32, REL32_1..5, SECTION, SECREL
//!   * symbols: defined (external/static), section symbols, absolute, undefined
//!   * undefined symbols are imported from kernel32.dll (via IAT) and, when
//!     referenced by a direct call, get a `jmp [rip+slot]` thunk.
//!
//! Links are non-relocatable (fixed image base, ASLR off), which is fine for
//! freshly built console programs and keeps the writer small.

const std = @import("std");

pub const Options = struct {
    entry: []const u8 = "bplus_start",
    subsystem: u16 = 3, // 3 = console, 2 = windows
    is_dll: bool = false,
    image_base: u64 = 0x140000000,
    default_dll: []const u8 = "kernel32.dll",
    /// Export every defined external function (DLL mode).
    export_all: bool = false,
};

const SectKind = enum { skip, text, rdata, data };

const Reloc = struct { offset: u32, sym: u32, kind: u16 };

const Section = struct {
    name: []const u8,
    data: []u8,
    characteristics: u32,
    relocs: []Reloc,
    kind: SectKind = .skip,
    out_offset: u32 = 0,
    rva: u32 = 0,
    index: u16 = 0,
};

const Symbol = struct {
    name: []const u8,
    value: u32,
    section: i16,
    class: u8,
    obj: usize,
};

const Object = struct {
    sections: []Section,
    symbols: []Symbol,
};

const RelocKind = struct {
    const addr64: u16 = 0x0001;
    const addr32: u16 = 0x0002;
    const addr32nb: u16 = 0x0003;
    const rel32: u16 = 0x0004;
    const rel32_1: u16 = 0x0005;
    const rel32_2: u16 = 0x0006;
    const rel32_3: u16 = 0x0007;
    const rel32_4: u16 = 0x0008;
    const rel32_5: u16 = 0x0009;
    const section: u16 = 0x000A;
    const secrel: u16 = 0x000B;
};

const image_scn_mem_execute: u32 = 0x20000000;
const image_scn_mem_write: u32 = 0x80000000;
const image_scn_lnk_remove: u32 = 0x00000800;

fn read16(b: []const u8, off: usize) u16 {
    return std.mem.readInt(u16, b[off..][0..2], .little);
}
fn read32(b: []const u8, off: usize) u32 {
    return std.mem.readInt(u32, b[off..][0..4], .little);
}
fn read64(b: []const u8, off: usize) u64 {
    return std.mem.readInt(u64, b[off..][0..8], .little);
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
fn alignUp(v: u32, a: u32) u32 {
    return (v + a - 1) / a * a;
}

fn isSkippedName(name: []const u8) bool {
    return std.mem.eql(u8, name, ".drectve") or
        std.mem.eql(u8, name, ".llvm_addrsig") or
        std.mem.eql(u8, name, ".file") or
        std.mem.eql(u8, name, ".comment") or
        std.mem.startsWith(u8, name, ".debug") or
        std.mem.startsWith(u8, name, ".llvm");
}

fn classify(chars: u32, name: []const u8) SectKind {
    if (chars & image_scn_lnk_remove != 0) return .skip;
    if (isSkippedName(name)) return .skip;
    if (chars & image_scn_mem_execute != 0) return .text;
    if (chars & image_scn_mem_write == 0) return .rdata;
    return .data;
}

fn parseObject(allocator: std.mem.Allocator, bytes: []const u8, obj_idx: usize) !Object {
    if (bytes.len < 20) return error.TruncatedCoff;
    if (read16(bytes, 0) != 0x8664) return error.NotX64Coff;

    const num_sections = read16(bytes, 2);
    const symtab_off = read32(bytes, 8);
    const num_symbols = read32(bytes, 12);
    const opt_size = read16(bytes, 16);
    const section_base: usize = 20 + opt_size;

    const strtab_off: usize = @as(usize, symtab_off) + @as(usize, num_symbols) * 18;

    const NameCtx = struct {
        bytes: []const u8,
        strtab_off: usize,
        fn longName(self: @This(), off: u32) []const u8 {
            const start = self.strtab_off + off;
            if (start >= self.bytes.len) return "";
            var end = start;
            while (end < self.bytes.len and self.bytes[end] != 0) : (end += 1) {}
            return self.bytes[start..end];
        }
    };
    const nctx = NameCtx{ .bytes = bytes, .strtab_off = strtab_off };

    var sections = try allocator.alloc(Section, num_sections);
    for (0..num_sections) |i| {
        const off = section_base + i * 40;
        if (off + 40 > bytes.len) return error.TruncatedCoff;
        const raw_name = bytes[off .. off + 8];
        var name: []const u8 = std.mem.trimRight(u8, raw_name, "\x00");
        if (name.len > 1 and name[0] == '/') {
            const num = std.fmt.parseInt(u32, name[1..], 10) catch 0;
            name = nctx.longName(num);
        }
        const raw_size = read32(bytes, off + 16);
        const raw_ptr = read32(bytes, off + 20);
        const rel_ptr = read32(bytes, off + 24);
        const num_rel = read16(bytes, off + 32);
        const chars = read32(bytes, off + 36);

        const data = try allocator.alloc(u8, raw_size);
        if (raw_size > 0) {
            if (@as(usize, raw_ptr) + raw_size > bytes.len) return error.TruncatedCoff;
            @memcpy(data, bytes[raw_ptr .. @as(usize, raw_ptr) + raw_size]);
        }

        const relocs = try allocator.alloc(Reloc, num_rel);
        for (0..num_rel) |r| {
            const roff = @as(usize, rel_ptr) + r * 10;
            if (roff + 10 > bytes.len) return error.TruncatedCoff;
            relocs[r] = .{
                .offset = read32(bytes, roff),
                .sym = read32(bytes, roff + 4),
                .kind = read16(bytes, roff + 8),
            };
        }

        sections[i] = .{
            .name = try allocator.dupe(u8, name),
            .data = data,
            .characteristics = chars,
            .relocs = relocs,
            .kind = classify(chars, name),
            .index = @intCast(i + 1),
        };
    }

    var symbols = try allocator.alloc(Symbol, num_symbols);
    for (symbols) |*s| s.* = .{ .name = "", .value = 0, .section = 0, .class = 0, .obj = obj_idx };
    var i: usize = 0;
    while (i < num_symbols) {
        const off = @as(usize, symtab_off) + i * 18;
        if (off + 18 > bytes.len) return error.TruncatedCoff;
        const raw_name = bytes[off .. off + 8];
        var name: []const u8 = undefined;
        if (raw_name[0] == 0 and raw_name[1] == 0 and raw_name[2] == 0 and raw_name[3] == 0) {
            name = nctx.longName(read32(bytes, off + 4));
        } else {
            name = std.mem.trimRight(u8, raw_name, "\x00");
        }
        const value = read32(bytes, off + 8);
        const section = @as(i16, @bitCast(read16(bytes, off + 12)));
        const class = bytes[off + 16];
        const aux = bytes[off + 17];

        symbols[i] = .{
            .name = try allocator.dupe(u8, name),
            .value = value,
            .section = section,
            .class = class,
            .obj = obj_idx,
        };
        i += 1 + aux; // auxiliary records keep their slot indices
    }

    return .{ .sections = sections, .symbols = symbols };
}

fn isImpName(name: []const u8) bool {
    return std.mem.startsWith(u8, name, "__imp_");
}

fn impTarget(name: []const u8) []const u8 {
    return if (isImpName(name)) name[6..] else name;
}

pub const LinkError = error{
    TruncatedCoff,
    NotX64Coff,
    MissingEntry,
    DuplicateSymbol,
    UnresolvedSymbol,
    TooManyImports,
};

pub fn linkObjects(
    allocator: std.mem.Allocator,
    object_bytes: []const []const u8,
    opts: Options,
) ![]u8 {
    var objects = try allocator.alloc(Object, object_bytes.len);
    for (object_bytes, 0..) |bytes, i| {
        objects[i] = try parseObject(allocator, bytes, i);
    }

    // в”Ђв”Ђ Collect defined and undefined symbols в”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђ
    var defined = std.StringHashMap(void).init(allocator);
    for (objects) |obj| {
        for (obj.symbols) |sym| {
            if (sym.section > 0 and sym.name.len > 0 and sym.class != 3) {
                if (defined.contains(sym.name)) return LinkError.DuplicateSymbol;
                try defined.put(sym.name, {});
            }
        }
    }

    var imports = std.StringHashMap(usize).init(allocator);
    var import_names = std.ArrayList([]const u8).init(allocator);
    var thunks = std.StringHashMap(usize).init(allocator);
    var thunk_names = std.ArrayList([]const u8).init(allocator);

    for (objects) |obj| {
        for (obj.symbols) |sym| {
            if (sym.section != 0 or sym.name.len == 0) continue;
            if (sym.class != 2) continue;
            if (defined.contains(sym.name)) continue;

            const target = impTarget(sym.name);
            if (!imports.contains(target)) {
                try imports.put(target, import_names.items.len);
                try import_names.append(sym.name);
            }
            if (!isImpName(sym.name) and !thunks.contains(sym.name)) {
                try thunks.put(sym.name, thunk_names.items.len);
                try thunk_names.append(sym.name);
            }
        }
    }

    // в”Ђв”Ђ Lay out sections в”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђ
    const text_align: u32 = 16;
    var text_size: u32 = 0;
    var rdata_size: u32 = 0;
    var data_size: u32 = 0;

    for (objects) |*obj| {
        for (obj.sections) |*sect| {
            if (sect.kind == .skip) continue;
            switch (sect.kind) {
                .text => {
                    text_size = alignUp(text_size, text_align);
                    sect.out_offset = text_size;
                    text_size += @intCast(sect.data.len);
                },
                .rdata => {
                    rdata_size = alignUp(rdata_size, 8);
                    sect.out_offset = rdata_size;
                    rdata_size += @intCast(sect.data.len);
                },
                .data => {
                    data_size = alignUp(data_size, 16);
                    sect.out_offset = data_size;
                    data_size += @intCast(sect.data.len);
                },
                .skip => {},
            }
        }
    }

    // thunks live in .text
    text_size = alignUp(text_size, text_align);
    const thunk_base_off = text_size;
    text_size += @as(u32, @intCast(thunk_names.items.len)) * 16;

    // в”Ђв”Ђ Import blob layout (inside .rdata) в”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђ
    const n_imports = import_names.items.len;
    const imp_base = alignUp(rdata_size, 8);
    const iat_off = imp_base;
    const iat_size = (@as(u32, @intCast(n_imports)) + 1) * 8; // + null terminator
    const ilt_off = iat_off + iat_size;
    const ilt_size = (@as(u32, @intCast(n_imports)) + 1) * 8;
    const desc_off = ilt_off + ilt_size;
    const desc_size: u32 = 40; // one descriptor + null terminator
    var hint_off = desc_off + desc_size;

    // compute hint/name offsets (needs the rva, but offsets are relative)
    const hint_offsets = try allocator.alloc(u32, n_imports);
    var cursor = hint_off;
    for (import_names.items, 0..) |full, i| {
        cursor = alignUp(cursor, 2);
        hint_offsets[i] = cursor;
        const name = impTarget(full);
        cursor += 2 + @as(u32, @intCast(name.len)) + 1;
    }
    hint_off = cursor;
    const dll_name_off = alignUp(cursor, 2);
    rdata_size = dll_name_off + @as(u32, @intCast(opts.default_dll.len)) + 1;

    // в”Ђв”Ђ RVAs в”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђ
    const sect_align: u32 = 0x1000;
    const text_rva: u32 = 0x1000;
    const rdata_rva: u32 = alignUp(text_rva + text_size, sect_align);
    const data_rva: u32 = alignUp(rdata_rva + rdata_size, sect_align);

    for (objects) |*obj| {
        for (obj.sections) |*sect| {
            sect.rva = switch (sect.kind) {
                .text => text_rva + sect.out_offset,
                .rdata => rdata_rva + sect.out_offset,
                .data => data_rva + sect.out_offset,
                .skip => 0,
            };
        }
    }

    const iat_rva = rdata_rva + iat_off;
    const thunk_rvas = try allocator.alloc(u32, thunk_names.items.len);
    for (thunk_rvas, 0..) |*t, i| {
        t.* = text_rva + thunk_base_off + @as(u32, @intCast(i)) * 16;
    }

    // в”Ђв”Ђ Symbol resolution в”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђ
    const Resolver = struct {
        objects: []Object,
        defined: *std.StringHashMap(void),
        imports: *std.StringHashMap(usize),
        thunks: *std.StringHashMap(usize),
        iat_rva: u32,
        thunk_rvas: []u32,

        fn findDef(self: @This(), name: []const u8) ?Symbol {
            for (self.objects) |obj| {
                for (obj.symbols) |s| {
                    if (s.section > 0 and std.mem.eql(u8, s.name, name)) return s;
                }
            }
            return null;
        }

        fn rva(self: @This(), sym: Symbol) !u32 {
            if (sym.section > 0) {
                const sect = self.objects[sym.obj].sections[@as(usize, @intCast(sym.section - 1))];
                return sect.rva + sym.value;
            }
            if (sym.section == -1) return sym.value; // absolute
            if (self.findDef(sym.name)) |def| return self.rva(def);
            if (self.imports.get(impTarget(sym.name))) |idx| {
                if (isImpName(sym.name)) return self.iat_rva + @as(u32, @intCast(idx)) * 8;
                if (self.thunks.get(sym.name)) |t| return self.thunk_rvas[t];
            }
            std.debug.print("native: unresolved symbol '{s}' (section {d}, class {d})\n", .{ sym.name, sym.section, sym.class });
            return LinkError.UnresolvedSymbol;
        }
    };
    const resolver = Resolver{
        .objects = objects,
        .defined = &defined,
        .imports = &imports,
        .thunks = &thunks,
        .iat_rva = iat_rva,
        .thunk_rvas = thunk_rvas,
    };

    // в”Ђв”Ђ Apply relocations в”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђ
    for (objects) |*obj| {
        for (obj.sections) |*sect| {
            if (sect.kind == .skip) continue;
            for (sect.relocs) |rel| {
                if (rel.sym >= obj.symbols.len) return LinkError.UnresolvedSymbol;
                const sym = obj.symbols[rel.sym];
                const raw = try resolver.rva(sym);
                const site = @as(u32, @intCast(sect.rva + rel.offset));

                switch (rel.kind) {
                    RelocKind.addr64 => {
                        if (rel.offset + 8 > sect.data.len) continue;
                        const addend = read64(sect.data, rel.offset);
                        put64(sect.data, rel.offset, @as(u64, raw) + addend);
                    },
                    RelocKind.addr32, RelocKind.addr32nb => {
                        if (rel.offset + 4 > sect.data.len) continue;
                        const addend = read32(sect.data, rel.offset);
                        put32(sect.data, rel.offset, raw +% addend);
                    },
                    RelocKind.rel32, RelocKind.rel32_1, RelocKind.rel32_2, RelocKind.rel32_3, RelocKind.rel32_4, RelocKind.rel32_5 => {
                        if (rel.offset + 4 > sect.data.len) continue;
                        const addend = @as(i64, @as(i32, @bitCast(read32(sect.data, rel.offset))));
                        const extra: i64 = switch (rel.kind) {
                            RelocKind.rel32_1 => 1,
                            RelocKind.rel32_2 => 2,
                            RelocKind.rel32_3 => 3,
                            RelocKind.rel32_4 => 4,
                            RelocKind.rel32_5 => 5,
                            else => 0,
                        };
                        const disp = @as(i64, raw) + addend - @as(i64, site + 4 + @as(u32, @intCast(extra)));
                        put32(sect.data, rel.offset, @as(u32, @bitCast(@as(i32, @intCast(disp)))));
                    },
                    RelocKind.section => {
                        if (rel.offset + 2 > sect.data.len) continue;
                        const target_sect = obj.sections[@as(usize, @intCast(if (sym.section > 0) sym.section - 1 else 0))];
                        put16(sect.data, rel.offset, target_sect.index);
                    },
                    RelocKind.secrel => {
                        if (rel.offset + 4 > sect.data.len) continue;
                        put32(sect.data, rel.offset, sym.value);
                    },
                    else => {}, // unknown relocation: leave as-is
                }
            }
        }
    }

    // в”Ђв”Ђ Build output section buffers в”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђ
    var text = try allocator.alloc(u8, text_size);
    @memset(text, 0);
    var rdata = try allocator.alloc(u8, rdata_size);
    @memset(rdata, 0);
    var data = try allocator.alloc(u8, data_size);
    @memset(data, 0);

    for (objects) |obj| {
        for (obj.sections) |sect| {
            switch (sect.kind) {
                .text => @memcpy(text[sect.out_offset..][0..sect.data.len], sect.data),
                .rdata => @memcpy(rdata[sect.out_offset..][0..sect.data.len], sect.data),
                .data => @memcpy(data[sect.out_offset..][0..sect.data.len], sect.data),
                .skip => {},
            }
        }
    }

    // thunks: jmp qword ptr [rip+disp32]
    for (thunk_names.items, 0..) |name, i| {
        const off = thunk_base_off + @as(u32, @intCast(i)) * 16;
        const slot_idx = imports.get(impTarget(name)).?;
        const slot_rva = iat_rva + @as(u32, @intCast(slot_idx)) * 8;
        const thunk_rva = text_rva + off;
        text[off + 0] = 0xFF;
        text[off + 1] = 0x25;
        put32(text, off + 2, slot_rva - (thunk_rva + 6));
        for (off + 6..off + 16) |pad| text[pad] = 0xCC;
    }

    // в”Ђв”Ђ Import tables в”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђ
    for (import_names.items, 0..) |full, i| {
        const name = impTarget(full);
        const hint_rva = rdata_rva + hint_offsets[i];
        put64(rdata, iat_off + i * 8, hint_rva);
        put64(rdata, ilt_off + i * 8, hint_rva);

        const ho = hint_offsets[i];
        put16(rdata, ho, 0);
        @memcpy(rdata[ho + 2 ..][0..name.len], name);
        rdata[ho + 2 + name.len] = 0;
    }

    // descriptor
    put32(rdata, desc_off + 0, rdata_rva + ilt_off);
    put32(rdata, desc_off + 4, 0);
    put32(rdata, desc_off + 8, 0);
    put32(rdata, desc_off + 12, rdata_rva + dll_name_off);
    put32(rdata, desc_off + 16, rdata_rva + iat_off);
    // terminator already zero

    @memcpy(rdata[dll_name_off..][0..opts.default_dll.len], opts.default_dll);
    rdata[dll_name_off + opts.default_dll.len] = 0;

    // в”Ђв”Ђ Entry point в”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђв”Ђ
    var entry_rva: u32 = 0;
    if (!opts.is_dll) {
        var found = false;
        outer: for (objects) |obj| {
            for (obj.symbols) |sym| {
                if (sym.section > 0 and std.mem.eql(u8, sym.name, opts.entry)) {
                    entry_rva = try resolver.rva(sym);
                    found = true;
                    break :outer;
                }
            }
        }
        if (!found) return LinkError.MissingEntry;
    }

    return try writePE(allocator, .{
        .text = text,
        .rdata = rdata,
        .data = data,
        .text_rva = text_rva,
        .rdata_rva = rdata_rva,
        .data_rva = data_rva,
        .entry_rva = entry_rva,
        .import_dir_rva = rdata_rva + desc_off,
        .import_dir_size = desc_size,
        .subsystem = opts.subsystem,
        .image_base = opts.image_base,
        .is_dll = opts.is_dll,
    });
}

const Layout = struct {
    text: []const u8,
    rdata: []const u8,
    data: []const u8,
    text_rva: u32,
    rdata_rva: u32,
    data_rva: u32,
    entry_rva: u32,
    import_dir_rva: u32,
    import_dir_size: u32,
    subsystem: u16,
    image_base: u64,
    is_dll: bool,
};

fn appendSection(
    out: []u8,
    off: usize,
    name: []const u8,
    vsize: u32,
    vaddr: u32,
    raw_size: u32,
    raw_ptr: u32,
    characteristics: u32,
) void {
    var nbuf: [8]u8 = .{0} ** 8;
    @memcpy(nbuf[0..@min(name.len, 8)], name[0..@min(name.len, 8)]);
    @memcpy(out[off..][0..8], &nbuf);
    put32(out, off + 8, vsize);
    put32(out, off + 12, vaddr);
    put32(out, off + 16, raw_size);
    put32(out, off + 20, raw_ptr);
    put32(out, off + 24, 0);
    put32(out, off + 28, 0);
    put16(out, off + 32, 0);
    put16(out, off + 34, 0);
    put32(out, off + 36, characteristics);
}

fn writePE(allocator: std.mem.Allocator, l: Layout) ![]u8 {
    const file_align: u32 = 0x200;
    const sect_align: u32 = 0x1000;
    const num_sections: u16 = 3;

    const text_raw = alignUp(@as(u32, @intCast(l.text.len)), file_align);
    const rdata_raw = alignUp(@as(u32, @intCast(l.rdata.len)), file_align);
    const data_raw = alignUp(@as(u32, @intCast(l.data.len)), file_align);

    const headers_size = alignUp(0x80 + 4 + 20 + 0xF0 + @as(u32, num_sections) * 40, file_align);

    const text_ptr = headers_size;
    const rdata_ptr = text_ptr + text_raw;
    const data_ptr = rdata_ptr + rdata_raw;

    const image_size = alignUp(l.data_rva + @as(u32, @intCast(l.data.len)), sect_align);

    var out = std.ArrayList(u8).init(allocator);
    errdefer out.deinit();
    try out.ensureTotalCapacity(data_ptr + data_raw);
    try out.appendNTimes(0, @intCast(headers_size));

    // DOS header
    out.items[0] = 'M';
    out.items[1] = 'Z';
    put32(out.items, 0x3C, 0x80);

    // PE signature
    const pe_off: usize = 0x80;
    out.items[pe_off + 0] = 'P';
    out.items[pe_off + 1] = 'E';
    out.items[pe_off + 2] = 0;
    out.items[pe_off + 3] = 0;

    // COFF file header
    const fh = pe_off + 4;
    var characteristics: u16 = 0x0001 | 0x0002 | 0x0020; // relocs stripped, executable, large address aware
    if (l.is_dll) characteristics |= 0x2000;
    put16(out.items, fh + 0, 0x8664);
    put16(out.items, fh + 2, num_sections);
    put32(out.items, fh + 4, 0);
    put32(out.items, fh + 8, 0);
    put32(out.items, fh + 12, 0);
    put16(out.items, fh + 16, 0xF0);
    put16(out.items, fh + 18, characteristics);

    // optional header (PE32+)
    const oh = fh + 20;
    put16(out.items, oh + 0, 0x020B);
    out.items[oh + 2] = 1; // linker major
    out.items[oh + 3] = 0;
    put32(out.items, oh + 4, text_raw); // size of code
    put32(out.items, oh + 8, rdata_raw + data_raw); // size of initialized data
    put32(out.items, oh + 12, 0);
    put32(out.items, oh + 16, l.entry_rva);
    put32(out.items, oh + 20, l.text_rva); // base of code
    put64(out.items, oh + 24, l.image_base);
    put32(out.items, oh + 32, sect_align);
    put32(out.items, oh + 36, file_align);
    put16(out.items, oh + 40, 6); // major OS
    put16(out.items, oh + 42, 0);
    put16(out.items, oh + 44, 0); // image major
    put16(out.items, oh + 46, 0);
    put16(out.items, oh + 48, 6); // subsystem major
    put16(out.items, oh + 50, 0);
    put32(out.items, oh + 52, 0);
    put32(out.items, oh + 56, image_size);
    put32(out.items, oh + 60, headers_size);
    put32(out.items, oh + 64, 0); // checksum
    put16(out.items, oh + 68, l.subsystem);
    put16(out.items, oh + 70, 0); // dll characteristics: no ASLR
    put64(out.items, oh + 72, 0x100000); // stack reserve
    put64(out.items, oh + 80, 0x10000); // stack commit
    put64(out.items, oh + 88, 0x100000); // heap reserve
    put64(out.items, oh + 96, 0x10000); // heap commit
    put32(out.items, oh + 104, 0);
    put32(out.items, oh + 108, 16); // number of data directories

    // data directories: [1] = import
    const dd = oh + 112;
    put32(out.items, dd + 8, l.import_dir_rva);
    put32(out.items, dd + 12, l.import_dir_size);

    // section table
    const st = oh + 0xF0;
    appendSection(out.items, st, ".text", @intCast(l.text.len), l.text_rva, text_raw, text_ptr, 0x60000020);
    appendSection(out.items, st + 40, ".rdata", @intCast(l.rdata.len), l.rdata_rva, rdata_raw, rdata_ptr, 0x40000040);
    appendSection(out.items, st + 80, ".data", @intCast(l.data.len), l.data_rva, data_raw, data_ptr, 0xC0000040);

    // raw data
    try out.appendSlice(l.text);
    try out.appendNTimes(0, text_raw - @as(u32, @intCast(l.text.len)));
    try out.appendSlice(l.rdata);
    try out.appendNTimes(0, rdata_raw - @as(u32, @intCast(l.rdata.len)));
    try out.appendSlice(l.data);
    try out.appendNTimes(0, data_raw - @as(u32, @intCast(l.data.len)));

    return try out.toOwnedSlice();
}
