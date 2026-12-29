//! Cutting a window's name to the room there is for it.

const std = @import("std");

/// The start of `text` that fits `max` bytes, never ending inside a character: Windows
/// refuses to convert half of one and GLib rejects it, and the old title would stay.
pub fn cut(text: []const u8, max: usize) []const u8 {
    var end = @min(text.len, max);
    while (end > 0 and end < text.len and text[end] & 0xc0 == 0x80) end -= 1;
    return text[0..end];
}

test "a title is cut at a character" {
    try std.testing.expectEqualStrings("Notes", cut("Notes", 5));
    try std.testing.expectEqualStrings("Not", cut("Notes", 3));
    try std.testing.expectEqualStrings("da", cut("dağ", 3));
    try std.testing.expectEqualStrings("dağ", cut("dağ", 4));
    try std.testing.expectEqualStrings("", cut("ğ", 1));
}
