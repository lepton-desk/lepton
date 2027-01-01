//! What the page entrusts to the core (`app.keep`): one value, held in this process's
//! memory, so it outlives the page and every process of the engine's. A draft is then
//! still there when the page ended by itself and was opened again (`recovery.zig`), or
//! was reloaded. Never written to disk, and gone when the application ends.
//!
//! The argument's first byte says what is asked: `store` and then the value's bytes,
//! `forget`, or nothing at all to read the value back (empty when there is none).

const std = @import("std");

pub const forget: u8 = 0;
pub const store: u8 = 1;
/// The largest value: it fits a request and a reply with their headers.
pub const max = 60 * 1024;

var bytes: [max]u8 = undefined;
var len: usize = 0;

/// Runs one `app.keep`; the answer is valid until the next.
pub fn run(argument: []const u8) error{ Malformed, TooLarge }![]const u8 {
    if (argument.len == 0) return bytes[0..len];
    switch (argument[0]) {
        forget => {
            if (argument.len != 1) return error.Malformed;
            len = 0;
        },
        store => {
            const value = argument[1..];
            if (value.len > max) return error.TooLarge;
            @memcpy(bytes[0..value.len], value);
            len = value.len;
        },
        else => return error.Malformed,
    }
    return "";
}

test "a value is kept until it is replaced or forgotten" {
    defer len = 0;
    try std.testing.expectEqualStrings("", try run(""));
    try std.testing.expectEqualStrings("", try run("\x01\"taslak\""));
    try std.testing.expectEqualStrings("\"taslak\"", try run(""));
    _ = try run("\x01[1]");
    try std.testing.expectEqualStrings("[1]", try run(""));
    // Refused whole: what was kept stays.
    const large: [max + 2]u8 = @splat(store);
    try std.testing.expectError(error.TooLarge, run(&large));
    try std.testing.expectError(error.Malformed, run("\x02x"));
    try std.testing.expectEqualStrings("[1]", try run(""));
    _ = try run("\x00");
    try std.testing.expectEqualStrings("", try run(""));
}
