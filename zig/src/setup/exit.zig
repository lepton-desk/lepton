//! What setup.exe's exit code says, for a script or a deployment tool that ran it. The
//! list is in `main.zig`. Free of Windows, so any host tests it.

const std = @import("std");

pub const cancelled = 6;

pub fn code(err: anyerror) u8 {
    return switch (err) {
        error.Newer => 2,
        error.Foreign => 3,
        error.InUse, error.Running => 4,
        error.CrcMismatch, error.Damaged, error.NoArchive, error.BadName, error.Unsupported, error.NoManifest, error.BadManifest => 5,
        error.Cancelled => cancelled,
        else => 1,
    };
}

/// The code of a window that closed: the same one `/S` gives for `err`. Closed with
/// nothing done and nothing wrong, the user cancelled.
pub fn closed(done: bool, err: ?anyerror) u8 {
    if (done) return 0;
    return if (err) |reason| code(reason) else cancelled;
}

test "a closed window says what /S says" {
    try std.testing.expectEqual(0, closed(true, null));
    try std.testing.expectEqual(cancelled, closed(false, null));
    try std.testing.expectEqual(cancelled, closed(false, error.Cancelled));
    try std.testing.expectEqual(2, closed(false, error.Newer));
    try std.testing.expectEqual(3, closed(false, error.Foreign));
    try std.testing.expectEqual(4, closed(false, error.InUse));
    try std.testing.expectEqual(4, closed(false, error.Running));
    try std.testing.expectEqual(5, closed(false, error.CrcMismatch));
    try std.testing.expectEqual(1, closed(false, error.Windows));
}
