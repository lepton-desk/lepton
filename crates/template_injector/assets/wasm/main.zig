//! The page's WebAssembly module: every `export fn` here is a function the page can call.
//!
//! `lepton build` and `lepton dev` compile this file to `public/page.wasm`
//! (`"wasm": { "source": … }` in lepton.config.json), and `src/wasm.ts` (or `.js`) loads it.
//! It runs inside the page: for the machine itself, its files and processes, write a
//! command in `src-lepton/main.zig` instead.

const std = @import("std");

/// How full the channel's ring is, in thousandths.
export fn ringUsedPermille(free: u32, capacity: u32) u32 {
    if (capacity == 0 or free > capacity) return 0;
    return @intCast(@as(u64, capacity - free) * 1000 / capacity);
}

// `zig test src-wasm/main.zig`
test ringUsedPermille {
    try std.testing.expectEqual(0, ringUsedPermille(64, 64));
    try std.testing.expectEqual(250, ringUsedPermille(48, 64));
    try std.testing.expectEqual(1000, ringUsedPermille(0, std.math.maxInt(u32)));
    try std.testing.expectEqual(0, ringUsedPermille(1, 0));
}
