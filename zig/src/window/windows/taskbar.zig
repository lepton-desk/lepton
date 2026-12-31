//! The taskbar button's count and progress on Windows (`ITaskbarList3`).
//!
//! Windows has no count of its own for a desktop application: it lays a small icon over
//! the button. So the core draws one: a red disc with the number, at the size the
//! window's scale asks for, and with the number as its description for screen readers.
//! The shell copies the icon, so nothing is kept.
//!
//! Its own declarations rather than `c_windows`, which has neither `ITaskbarList3` nor a
//! reason to grow by the shell's headers; this file then builds and is tested alone. The
//! table's order and both ids were compared with `shobjidl.h`.

const std = @import("std");

const Handle = ?*anyopaque;
const HResult = i32;
const Guid = extern struct { a: u32, b: u16, c: u16, d: [8]u8 };

const clsid_taskbar_list: Guid = .{ .a = 0x56FDF344, .b = 0xFD6D, .c = 0x11D0, .d = .{ 0x95, 0x8A, 0x00, 0x60, 0x97, 0xC9, 0xA0, 0x90 } };
const iid_taskbar_list3: Guid = .{ .a = 0xEA1AFB91, .b = 0x9E28, .c = 0x4B86, .d = .{ 0x90, 0xE9, 0x9E, 0x9F, 0x8A, 0x5E, 0xEF, 0xAF } };

/// `ITaskbarList3` in the header's order; the methods not called here are only
/// their place in the table.
const TaskbarList3 = extern struct {
    table: *const extern struct {
        query_interface: *const anyopaque,
        add_ref: *const anyopaque,
        release: *const fn (*TaskbarList3) callconv(.winapi) u32,
        init: *const fn (*TaskbarList3) callconv(.winapi) HResult,
        add_tab: *const anyopaque,
        delete_tab: *const anyopaque,
        activate_tab: *const anyopaque,
        set_active_alt: *const anyopaque,
        mark_fullscreen_window: *const anyopaque,
        set_progress_value: *const fn (*TaskbarList3, Handle, u64, u64) callconv(.winapi) HResult,
        set_progress_state: *const fn (*TaskbarList3, Handle, c_int) callconv(.winapi) HResult,
        register_tab: *const anyopaque,
        unregister_tab: *const anyopaque,
        set_tab_order: *const anyopaque,
        set_tab_active: *const anyopaque,
        thumb_bar_add_buttons: *const anyopaque,
        thumb_bar_update_buttons: *const anyopaque,
        thumb_bar_set_image_list: *const anyopaque,
        set_overlay_icon: *const fn (*TaskbarList3, Handle, Handle, ?[*:0]const u16) callconv(.winapi) HResult,
    },
};

extern "ole32" fn CoCreateInstance(*const Guid, ?*anyopaque, u32, *const Guid, *?*TaskbarList3) callconv(.winapi) HResult;
extern "user32" fn RegisterWindowMessageW([*:0]const u16) callconv(.winapi) c_uint;

/// `TBPFLAG`.
const progress_none = 0;
const progress_busy = 1;
const progress_normal = 2;

/// The message the shell sends a window once its taskbar button exists, and again after
/// Explorer restarted: what was shown before is then shown anew.
pub fn buttonCreatedMessage() c_uint {
    return RegisterWindowMessageW(std.unicode.utf8ToUtf16LeStringLiteral("TaskbarButtonCreated"));
}

/// Progress of the button: none, going on for an unknown time, or thousandths.
pub const Progress = union(enum) { none, busy, part: u16 };

/// Shows `count` (0 for none) and `progress` on `window`'s button. False where the shell
/// has no taskbar.
pub fn show(window: Handle, dpi: u32, count: u32, progress: Progress) bool {
    var made: ?*TaskbarList3 = null;
    const in_process = 1; // CLSCTX_INPROC_SERVER
    if (CoCreateInstance(&clsid_taskbar_list, null, in_process, &iid_taskbar_list3, &made) < 0) return false;
    const list = made orelse return false;
    defer _ = list.table.release(list);
    if (list.table.init(list) < 0) return false;

    const state: c_int = switch (progress) {
        .none => progress_none,
        .busy => progress_busy,
        .part => progress_normal,
    };
    var shown = list.table.set_progress_state(list, window, state) >= 0;
    if (progress == .part) shown = list.table.set_progress_value(list, window, progress.part, 1000) >= 0 and shown;

    if (count == 0) return list.table.set_overlay_icon(list, window, null, null) >= 0 and shown;
    const icon = badge(count, dpi) orelse return false;
    defer _ = DestroyIcon(icon);
    var digits: [10]u8 = undefined;
    const text = std.fmt.bufPrint(&digits, "{d}", .{count}) catch return false;
    var description: [11]u16 = undefined;
    const units = std.unicode.utf8ToUtf16Le(&description, text) catch return false;
    description[units] = 0;
    return list.table.set_overlay_icon(list, window, icon, description[0..units :0].ptr) >= 0 and shown;
}

// --- the drawn count -----------------------------------------------------------------------

const BitmapInfo = extern struct {
    size: u32 = 40,
    width: i32,
    /// Negative: the first row is the top one.
    height: i32,
    planes: u16 = 1,
    bits: u16 = 32,
    compression: u32 = 0,
    image_bytes: u32 = 0,
    x_per_meter: i32 = 0,
    y_per_meter: i32 = 0,
    used: u32 = 0,
    important: u32 = 0,
};
const IconInfo = extern struct { is_icon: c_int, x: u32, y: u32, mask: Handle, color: Handle };
const Rect = extern struct { left: i32, top: i32, right: i32, bottom: i32 };

extern "gdi32" fn CreateCompatibleDC(Handle) callconv(.winapi) Handle;
extern "gdi32" fn DeleteDC(Handle) callconv(.winapi) c_int;
extern "gdi32" fn CreateDIBSection(Handle, *const BitmapInfo, u32, *?[*]u32, Handle, u32) callconv(.winapi) Handle;
extern "gdi32" fn CreateBitmap(c_int, c_int, u32, u32, ?*const anyopaque) callconv(.winapi) Handle;
extern "gdi32" fn SelectObject(Handle, Handle) callconv(.winapi) Handle;
extern "gdi32" fn DeleteObject(Handle) callconv(.winapi) c_int;
extern "gdi32" fn SetTextColor(Handle, u32) callconv(.winapi) u32;
extern "gdi32" fn SetBkMode(Handle, c_int) callconv(.winapi) c_int;
extern "gdi32" fn GdiFlush() callconv(.winapi) c_int;
extern "gdi32" fn CreateFontW(c_int, c_int, c_int, c_int, c_int, u32, u32, u32, u32, u32, u32, u32, u32, [*:0]const u16) callconv(.winapi) Handle;
extern "user32" fn DrawTextW(Handle, [*]const u16, c_int, *Rect, u32) callconv(.winapi) c_int;
extern "user32" fn CreateIconIndirect(*const IconInfo) callconv(.winapi) Handle;
extern "user32" fn DestroyIcon(Handle) callconv(.winapi) c_int;

/// White on this is 5.9:1.
const disc = [3]u8{ 0xC4, 0x2B, 0x1C };

/// What fits in the disc: the number up to 99, then `99+`, as Windows' own badges.
fn label(count: u32, out: *[3]u8) []const u8 {
    if (count > 99) return "99+";
    return std.fmt.bufPrint(out, "{d}", .{count}) catch unreachable; // two digits in three bytes
}

fn badge(count: u32, dpi: u32) Handle {
    const side = sideAt(dpi);
    const dc = CreateCompatibleDC(null) orelse return null;
    defer _ = DeleteDC(dc);
    var pixels: ?[*]u32 = null;
    const color = CreateDIBSection(dc, &.{ .width = side, .height = -side }, 0, &pixels, null, 0) orelse return null;
    defer _ = DeleteObject(color);
    const area: usize = @intCast(side * side);
    if (!paint(dc, color, (pixels orelse return null)[0..area], side, count)) return null;
    // Unused beside a colour bitmap with alpha, and still asked for.
    const mask = CreateBitmap(side, side, 1, 1, null) orelse return null;
    defer _ = DeleteObject(mask);
    return CreateIconIndirect(&.{ .is_icon = 1, .x = 0, .y = 0, .mask = mask, .color = color });
}

/// The small icon's size at the window's scale: 16 at 100 %.
fn sideAt(dpi: u32) i32 {
    return @intCast(std.math.clamp(16 * dpi / 96, 16, 64));
}

/// Draws the disc and the number into `pixels` (BGRA, straight alpha). GDI writes no alpha,
/// so the text is drawn white on black first and read back as how much of each pixel it
/// covers.
fn paint(dc: Handle, bitmap: Handle, pixels: []u32, side: i32, count: u32) bool {
    @memset(pixels, 0);
    var room: [3]u8 = undefined;
    const text = label(count, &room);
    var wide: [3]u16 = undefined;
    for (text, 0..) |byte, index| wide[index] = byte;

    // The digits' height for one, two and three characters, in hundredths of the side.
    const share: i32 = ([_]i32{ 88, 70, 50 })[text.len - 1];
    const height = @divTrunc(side * share, 100);
    const font = CreateFontW(-height, 0, 0, 0, 600, 0, 0, 0, 1, 0, 0, 4, 0, std.unicode.utf8ToUtf16LeStringLiteral("Segoe UI")) orelse return false;
    defer _ = DeleteObject(font);
    const old_bitmap = SelectObject(dc, bitmap) orelse return false;
    defer _ = SelectObject(dc, old_bitmap);
    const old_font = SelectObject(dc, font);
    defer _ = SelectObject(dc, old_font);
    _ = SetTextColor(dc, 0x00FFFFFF);
    _ = SetBkMode(dc, 1); // TRANSPARENT
    // Segoe UI's line has its middle 6 % of the height above the digits' own: lifted by it.
    const lift = @divTrunc(height * 6 + 50, 100);
    var rect: Rect = .{ .left = -side, .top = -side - lift, .right = side * 2, .bottom = side * 2 - lift };
    const centred = 0x1 | 0x4 | 0x20 | 0x100 | 0x800; // CENTER, VCENTER, SINGLELINE, NOCLIP, NOPREFIX
    if (DrawTextW(dc, &wide, @intCast(text.len), &rect, centred) == 0) return false;
    _ = GdiFlush();

    const middle = @as(f32, @floatFromInt(side)) / 2;
    for (pixels, 0..) |*pixel, index| {
        const x: f32 = @floatFromInt(index % @as(usize, @intCast(side)));
        const y: f32 = @floatFromInt(index / @as(usize, @intCast(side)));
        const from_middle = std.math.hypot(x + 0.5 - middle, y + 0.5 - middle);
        const alpha = std.math.clamp(middle - from_middle + 0.5, 0, 1);
        const written = pixel.* >> 8 & 0xFF; // green: the same as the others, the text is grey
        pixel.* = @as(u32, @intFromFloat(alpha * 255 + 0.5)) << 24 |
            mix(disc[0], written) << 16 | mix(disc[1], written) << 8 | mix(disc[2], written);
    }
    return true;
}

/// `under`, with white over it as far as `cover` (0 to 255) says.
fn mix(under: u8, cover: u32) u32 {
    return (@as(u32, under) * (255 - cover) + 255 * cover) / 255;
}

test "a count past 99 is written 99+" {
    var room: [3]u8 = undefined;
    try std.testing.expectEqualStrings("7", label(7, &room));
    try std.testing.expectEqualStrings("99", label(99, &room));
    try std.testing.expectEqualStrings("99+", label(100, &room));
}

test "the icon follows the window's scale" {
    try std.testing.expectEqual(@as(i32, 16), sideAt(96));
    try std.testing.expectEqual(@as(i32, 24), sideAt(144));
    try std.testing.expectEqual(@as(i32, 32), sideAt(192));
}

test "a number is drawn inside the disc, on nothing outside it" {
    for ([_]u32{ 1, 42, 100 }) |count| {
        for ([_]i32{ 16, 24, 32 }) |side| {
            const dc = CreateCompatibleDC(null) orelse return error.NoDc;
            defer _ = DeleteDC(dc);
            var made: ?[*]u32 = null;
            const bitmap = CreateDIBSection(dc, &.{ .width = side, .height = -side }, 0, &made, null, 0) orelse return error.NoBitmap;
            defer _ = DeleteObject(bitmap);
            const pixels = made.?[0..@intCast(side * side)];
            try std.testing.expect(paint(dc, bitmap, pixels, side, count));
            // The corner is clear, the disc's edge is its own colour, and there is white ink.
            try std.testing.expectEqual(@as(u32, 0), pixels[0] >> 24);
            const top = pixels[@intCast(side + @divTrunc(side, 2))];
            try std.testing.expectEqual(@as(u32, 0xFFC42B1C), top);
            var ink: usize = 0;
            for (pixels) |pixel| ink += @intFromBool(pixel & 0xFF > 0xC0);
            try std.testing.expect(ink >= @as(usize, @intCast(@divTrunc(side, 4))));
        }
    }
}

test "an icon is made from it" {
    const icon = badge(12, 120) orelse return error.NoIcon;
    try std.testing.expect(DestroyIcon(icon) != 0);
}
