//! The same application installed by its `.msi`, found by the upgrade code both packages
//! carry (`installer.rs` derives it from the identifier) and removed when setup.exe takes
//! its place. Both install into one folder, so two entries in Settings → Apps would each
//! remove the other's files.
//!
//! `msi.dll` is loaded from System32 only, and only here: named in the import table it could
//! be taken from the folder setup.exe was downloaded to.

const std = @import("std");
const win = @import("win.zig");
const c = win.c;
const W = win.W;

/// A product code, `{8-4-4-4-12}`, and the NUL.
const Code = [39]u16;

const ui_none = 2;
const level_default = 0;
const state_absent = 2;

extern "kernel32" fn LoadLibraryExW(name: [*:0]const u16, file: ?*anyopaque, flags: c.DWORD) callconv(.winapi) ?*anyopaque;
extern "kernel32" fn GetProcAddress(module: *anyopaque, name: [*:0]const u8) callconv(.winapi) ?*const anyopaque;

const Library = struct {
    related: *const fn ([*:0]const u16, c.DWORD, c.DWORD, *Code) callconv(.winapi) c.UINT,
    info: *const fn (*const Code, [*:0]const u16, ?[*]u16, *c.DWORD) callconv(.winapi) c.UINT,
    ui: *const fn (c_int, ?*anyopaque) callconv(.winapi) c_int,
    configure: *const fn (*const Code, c_int, c_int, [*:0]const u16) callconv(.winapi) c.UINT,

    fn load() ?Library {
        const module = LoadLibraryExW(W("msi.dll"), null, c.LOAD_LIBRARY_SEARCH_SYSTEM32) orelse return null;
        return .{
            .related = @ptrCast(GetProcAddress(module, "MsiEnumRelatedProductsW") orelse return null),
            .info = @ptrCast(GetProcAddress(module, "MsiGetProductInfoW") orelse return null),
            .ui = @ptrCast(GetProcAddress(module, "MsiSetInternalUI") orelse return null),
            .configure = @ptrCast(GetProcAddress(module, "MsiConfigureProductExW") orelse return null),
        };
    }
};

/// The application as Windows Installer has it.
pub const Product = struct {
    code: Code,
    version: [32]u8 = undefined,
    version_len: usize = 0,
    /// Where it is installed; null when the package did not say.
    dir: ?win.Path = null,

    pub fn versionText(product: *const Product) []const u8 {
        return product.version[0..product.version_len];
    }

    /// Whether it is installed in `dir`. One that names no folder is: the MSI has only ever
    /// had the one this setup uses.
    pub fn in(product: *const Product, dir: *const win.Path) bool {
        const own = if (product.dir) |*path| path.plain() else return true;
        const other = dir.plain();
        return c.CompareStringOrdinal(own.ptr, @intCast(own.len), other.ptr, @intCast(other.len), c.TRUE) == c.CSTR_EQUAL;
    }

    /// Removes it without a window. Its registry values and shortcut go too, so this comes
    /// before setup.exe writes its own.
    pub fn remove(product: *const Product) win.Error!void {
        const library = Library.load() orelse return win.failed(c.ERROR_MOD_NOT_FOUND);
        _ = library.ui(ui_none, null);
        const status = library.configure(&product.code, level_default, state_absent, W("REBOOT=ReallySuppress"));
        switch (status) {
            c.ERROR_SUCCESS, c.ERROR_SUCCESS_REBOOT_REQUIRED, c.ERROR_UNKNOWN_PRODUCT => {},
            else => return win.failed(@intCast(status)),
        }
    }
};

/// The product whose upgrade code is `upgrade`. The MSI replaces every other version of
/// itself, so there is one at most.
pub fn find(upgrade: []const u8) ?Product {
    if (upgrade.len == 0) return null;
    var units: [64]u16 = undefined;
    const wanted = win.wide(&units, upgrade) catch return null;
    const library = Library.load() orelse return null;
    var product: Product = .{ .code = undefined };
    if (library.related(wanted.ptr, 0, 0, &product.code) != c.ERROR_SUCCESS) return null;

    var value: [win.Path.max]u16 = undefined;
    if (text(library, &product.code, W("VersionString"), &value)) |version| {
        if (version.len <= product.version.len) {
            for (version, product.version[0..version.len]) |unit, *byte| byte.* = std.math.cast(u8, unit) orelse '?';
            product.version_len = version.len;
        }
    }
    if (text(library, &product.code, W("InstallLocation"), &value)) |location| {
        const trimmed = std.mem.trimEnd(u16, location, W("\\"));
        if (trimmed.len > 0) product.dir = win.Path.of(trimmed) catch null;
    }
    return product;
}

fn text(library: Library, code: *const Code, name: [*:0]const u16, out: []u16) ?[]const u16 {
    var len: c.DWORD = @intCast(out.len);
    if (library.info(code, name, out.ptr, &len) != c.ERROR_SUCCESS) return null;
    return out[0..len];
}
