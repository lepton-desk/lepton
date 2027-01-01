//! What happens when the process that draws the page ends by itself — out of memory, a
//! graphics driver, a security program: without this the window stays open and empty.
//!
//! The page is opened again. One that ends over and over is not: after `limit` times in
//! `within_ms` the window shows a page of the core's own that says so, with a link that
//! starts afresh and one that closes the application (a window without a title bar has no
//! other button; the page's own are gone). What the page had entrusted to the core comes back
//! with `app.keep` (`kept.zig`). `window.recover: false` leaves it all to the engine, as
//! before.
//!
//! This file is the rule and the page; each engine's view hears of the end its own way
//! and does the reopening.

const std = @import("std");
const secret = @import("secret.zig");
const transport = @import("transport.zig");

pub const enabled = @import("build_options").recover;

pub const limit = 3;
pub const within_ms = 60_000;

/// The path of the stopped page, under the run's key.
pub const stopped_name = "/stopped";

pub const Action = enum { reopen, stop };

pub const Recovery = struct {
    /// When the page was last reopened, oldest first.
    times: [limit]u64 = @splat(0),
    count: usize = 0,

    /// The page ended at `now_ms`. A stop forgets the past: what the user starts again
    /// from there gets its full number of tries.
    pub fn ended(self: *Recovery, now_ms: u64) Action {
        var recent: usize = 0;
        for (self.times[0..self.count]) |at| {
            if (now_ms -| at >= within_ms) continue;
            self.times[recent] = at;
            recent += 1;
        }
        self.count = recent;
        if (recent == limit) {
            self.count = 0;
            return .stop;
        }
        self.times[recent] = now_ms;
        self.count = recent + 1;
        return .reopen;
    }

    /// `ended` now, said in the terminal.
    pub fn decide(self: *Recovery, what: []const u8) Action {
        const io = std.Io.Threaded.global_single_threaded.io();
        const now = std.Io.Clock.Timestamp.now(io, .awake).raw.nanoseconds;
        const action = self.ended(@intCast(@divTrunc(@max(now, 0), std.time.ns_per_ms)));
        @import("../../report.zig").fact("page", .warn, "{s} ended by itself; {s}", .{ what, switch (action) {
            .reopen => "opened again",
            .stop => "too often, so the window says so instead",
        } });
        return action;
    }
};

/// The stopped page's address.
pub fn stoppedAddress(out: []u8) error{NoSpaceLeft}![:0]const u8 {
    return std.fmt.bufPrintSentinel(out, "{s}/__lepton/{s}{s}", .{ transport.core_origin, secret.get(), stopped_name }, 0);
}

const before_home =
    \\<!doctype html><html lang="en"><meta charset="utf-8"><meta name="color-scheme" content="light dark">
    \\<style>
    \\body{margin:0;min-height:100vh;display:grid;place-content:center;justify-items:start;gap:16px;padding:24px;box-sizing:border-box;font:16px/1.5 system-ui,sans-serif}
    \\p,nav{margin:0;max-width:36em}
    \\nav{display:flex;flex-wrap:wrap;gap:12px}
    \\header{position:fixed;inset:0 0 auto;height:32px;app-region:drag}
    \\a{color:inherit;border:1px solid;border-radius:6px;padding:10px 18px;text-decoration:none}
    \\a:focus-visible{outline:3px solid Highlight;outline-offset:2px}
    \\</style>
    \\<header></header>
    \\<p id="says">This window stopped working several times in a row.</p>
    \\<nav><a id="again" href="
;
const after_home =
    \\/">Try again</a><a id="shut" href="close">Close</a></nav>
    \\<script>
    \\again.focus();
    \\if (/^tr\b/i.test(navigator.language)) {
    \\  document.documentElement.lang = "tr";
    \\  says.textContent = "Bu pencere art arda birkaç kez çalışmayı durdurdu.";
    \\  again.textContent = "Yeniden dene";
    \\  shut.textContent = "Kapat";
    \\}
    \\</script>
;

var page: [before_home.len + 300 + after_home.len]u8 = undefined;

/// The stopped page, its link leading to the application's start: under `origin` (the dev
/// server's), or the core's own when that is empty. Valid for the run.
pub fn stoppedPage(origin: []const u8) []const u8 {
    const home = origin[0..@min(origin.len, 300)];
    return std.fmt.bufPrint(&page, "{s}{s}{s}", .{ before_home, home, after_home }) catch before_home;
}

test "a page is reopened three times in a minute, then stopped, then counted afresh" {
    var recovery: Recovery = .{};
    try std.testing.expectEqual(Action.reopen, recovery.ended(1_000));
    try std.testing.expectEqual(Action.reopen, recovery.ended(2_000));
    try std.testing.expectEqual(Action.reopen, recovery.ended(3_000));
    try std.testing.expectEqual(Action.stop, recovery.ended(4_000));
    try std.testing.expectEqual(Action.reopen, recovery.ended(5_000));
}

test "ends far apart are always reopened" {
    var recovery: Recovery = .{};
    for (0..10) |turn| try std.testing.expectEqual(Action.reopen, recovery.ended(turn * 30_000));
}

test "the stopped page links to the application's start" {
    try std.testing.expect(std.mem.indexOf(u8, stoppedPage(""), "href=\"/\"") != null);
    try std.testing.expect(std.mem.indexOf(u8, stoppedPage("http://localhost:5173"), "href=\"http://localhost:5173/\"") != null);
    // Beside the stopped page under the run's key: the core's own `close`.
    try std.testing.expect(std.mem.indexOf(u8, stoppedPage(""), "href=\"" ++ transport.close_name[1..] ++ "\"") != null);
    var out: [256]u8 = undefined;
    const address = try stoppedAddress(&out);
    try std.testing.expectEqualStrings(stopped_name, secret.corePath(address[transport.core_origin.len..]).?);
}
