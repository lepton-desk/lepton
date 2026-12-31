//! The application while it runs, found and closed through Windows' Restart Manager: it
//! knows which processes hold the program's file, and asks them to end as signing out does
//! (`WM_ENDSESSION`, which Lepton's window answers as its close button). Nothing is ended
//! by force: one that does not go within Windows' own wait is left running.

const std = @import("std");
const win = @import("win.zig");
const c = win.c;

const Session = struct {
    handle: c.DWORD,

    /// A session watching `program`, or null when Windows gives none.
    fn open(program: *const win.Path) ?Session {
        var handle: c.DWORD = 0;
        // CCH_RM_SESSION_KEY (a GUID in hexadecimal) and the NUL.
        var key: [2 * @sizeOf(c.GUID) + 1]u16 = @splat(0);
        if (c.RmStartSession(&handle, 0, &key) != c.ERROR_SUCCESS) return null;
        const session: Session = .{ .handle = handle };
        var files = [_]c.LPCWSTR{program.plain().ptr};
        if (c.RmRegisterResources(handle, files.len, &files, 0, null, 0, null) != c.ERROR_SUCCESS) {
            session.close();
            return null;
        }
        return session;
    }

    fn close(session: Session) void {
        _ = c.RmEndSession(session.handle);
    }

    /// Whether a process of the user's holds the file. A service (a virus scanner) or
    /// Explorer reading it for a moment is not the application running.
    fn busy(session: Session) bool {
        var found: [16]c.RM_PROCESS_INFO = undefined;
        var needed: c.UINT = 0;
        var count: c.UINT = found.len;
        var reasons: c.DWORD = 0;
        switch (c.RmGetList(session.handle, &needed, &count, &found, &reasons)) {
            c.ERROR_SUCCESS => {},
            c.ERROR_MORE_DATA => return true,
            else => return false,
        }
        for (found[0..count]) |process| {
            if (process.ApplicationType != c.RmService and process.ApplicationType != c.RmExplorer) return true;
        }
        return false;
    }
};

/// Whether `program` runs. False too when Windows cannot say: the file calls that follow
/// then answer `error.InUse` themselves.
pub fn is(program: *const win.Path) bool {
    const session = Session.open(program) orelse return false;
    defer session.close();
    return session.busy();
}

/// Asks every running copy of `program` to close and waits for it. `error.InUse` when one
/// is still there afterwards.
pub fn close(program: *const win.Path) win.Error!void {
    {
        const session = Session.open(program) orelse return error.InUse;
        defer session.close();
        if (!session.busy()) return;
        _ = c.RmShutdown(session.handle, 0, null);
    }
    // Asked in a new session: the one that closed them keeps them listed, as stopped, for
    // a restart (measured: the program had ended with 0 and was still called running).
    if (is(program)) return error.InUse;
}
