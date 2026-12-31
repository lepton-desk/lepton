//! What the page shows on the application's taskbar button (`window.taskbar`): a count,
//! a progress, both or neither. One command carries the whole state, so what is left out
//! is cleared and the page never has to remember what it showed before.
//!
//! The argument is six bytes: `u32` count (LE, 0 for none), then `u16` progress (LE) in
//! thousandths, `no_progress` or `busy`. The platforms draw it: `window/windows/taskbar.zig`
//! and `platform/linux/portal.zig` (`showTaskbar`).

const std = @import("std");

pub const no_progress: u16 = 0xFFFF;
pub const busy: u16 = 0xFFFE;
/// A finished progress: the unit is a thousandth.
pub const whole: u16 = 1000;

pub const State = struct {
    count: u32 = 0,
    progress: u16 = no_progress,

    pub fn isEmpty(self: State) bool {
        return self.count == 0 and self.progress == no_progress;
    }

    /// Null when the bytes are not a state: another length, or a progress past `whole`.
    pub fn parse(argument: []const u8) ?State {
        if (argument.len != 6) return null;
        const state: State = .{
            .count = std.mem.readInt(u32, argument[0..4], .little),
            .progress = std.mem.readInt(u16, argument[4..6], .little),
        };
        if (state.progress > whole and state.progress != busy and state.progress != no_progress) return null;
        return state;
    }
};

test "a state is six bytes, and a progress past the whole is refused" {
    const both = State.parse(&.{ 12, 0, 0, 0, 0x90, 0x01 }).?;
    try std.testing.expectEqual(@as(u32, 12), both.count);
    try std.testing.expectEqual(@as(u16, 400), both.progress);
    try std.testing.expect(State.parse(&.{ 0, 0, 0, 0, 0xFF, 0xFF }).?.isEmpty());
    try std.testing.expectEqual(busy, State.parse(&.{ 0, 0, 0, 0, 0xFE, 0xFF }).?.progress);
    try std.testing.expectEqual(null, State.parse(&.{ 0, 0, 0, 0, 0xE9, 0x03 }));
    try std.testing.expectEqual(null, State.parse(&.{ 1, 0, 0, 0 }));
}
