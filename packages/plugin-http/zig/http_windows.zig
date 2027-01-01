//! Requests on Windows: WinHTTP, which brings the system's certificates, proxy settings and
//! security updates.
//!
//! Everything here is called from one thread, the window's. WinHTTP works on threads of its
//! own and reports through `onStatus`, which only leaves a note in the `Hop` and wakes the
//! window's loop; [`Client.drain`], called every turn, reads the notes and does the rest. The
//! one thing `onStatus` decides is whether the address a name resolved to may be connected
//! to, because that has to be before the connection is made.
//!
//! Redirects are followed here and not by WinHTTP, which would not ask the scope. Each is a
//! `Hop` with handles of its own.

const std = @import("std");
const address = @import("address.zig");
const message = @import("message.zig");

const Handle = *anyopaque;
const StatusCallback = *const fn (handle: Handle, context: usize, status: u32, info: ?*anyopaque, len: u32) callconv(.winapi) void;

extern "winhttp" fn WinHttpOpen(agent: [*:0]const u16, access: u32, proxy: ?[*:0]const u16, bypass: ?[*:0]const u16, flags: u32) callconv(.winapi) ?Handle;
extern "winhttp" fn WinHttpConnect(session: Handle, host: [*:0]const u16, port: u16, reserved: u32) callconv(.winapi) ?Handle;
extern "winhttp" fn WinHttpOpenRequest(connection: Handle, method: [*:0]const u16, target: [*:0]const u16, version: ?[*:0]const u16, referrer: ?[*:0]const u16, accept: ?*const ?[*:0]const u16, flags: u32) callconv(.winapi) ?Handle;
extern "winhttp" fn WinHttpAddRequestHeaders(request: Handle, headers: [*]const u16, len: u32, modifiers: u32) callconv(.winapi) c_int;
extern "winhttp" fn WinHttpSendRequest(request: Handle, headers: ?[*]const u16, headers_len: u32, body: ?[*]const u8, body_len: u32, total_len: u32, context: usize) callconv(.winapi) c_int;
extern "winhttp" fn WinHttpReceiveResponse(request: Handle, reserved: ?*anyopaque) callconv(.winapi) c_int;
extern "winhttp" fn WinHttpQueryHeaders(request: Handle, level: u32, name: ?[*:0]const u16, buffer: ?*anyopaque, len: *u32, index: ?*u32) callconv(.winapi) c_int;
extern "winhttp" fn WinHttpQueryDataAvailable(request: Handle, available: ?*u32) callconv(.winapi) c_int;
extern "winhttp" fn WinHttpReadData(request: Handle, buffer: [*]u8, len: u32, read: ?*u32) callconv(.winapi) c_int;
extern "winhttp" fn WinHttpQueryOption(handle: Handle, option: u32, buffer: ?*anyopaque, len: *u32) callconv(.winapi) c_int;
extern "winhttp" fn WinHttpSetOption(handle: Handle, option: u32, buffer: ?*const anyopaque, len: u32) callconv(.winapi) c_int;
extern "winhttp" fn WinHttpSetStatusCallback(handle: Handle, callback: ?StatusCallback, notifications: u32, reserved: usize) callconv(.winapi) ?*const anyopaque;
extern "winhttp" fn WinHttpSetTimeouts(handle: Handle, resolve: c_int, connect: c_int, send: c_int, receive: c_int) callconv(.winapi) c_int;
extern "winhttp" fn WinHttpCloseHandle(handle: Handle) callconv(.winapi) c_int;
extern "kernel32" fn GetLastError() callconv(.winapi) u32;

/// winhttp.h's names, in its order.
const c = struct {
    const flag_async = 0x10000000;
    const flag_escape_disable = 0x40;
    const flag_secure = 0x00800000;
    const access_automatic_proxy = 4;
    const addreq_add = 0x20000000;
    const addreq_replace = 0x80000000;
    const option_context_value = 45;
    const option_disable_feature = 63;
    const option_connection_info = 93;
    const option_decompression = 118;
    const option_enable_http_protocol = 133;
    const decompression_all = 0x3;
    const protocol_http2 = 0x1;
    const disable_cookies = 0x1;
    const disable_redirects = 0x2;
    const disable_authentication = 0x4;
    const query_status_code = 19;
    const query_raw_headers_crlf = 22;
    const query_location = 33;
    const query_number = 0x20000000;
    const status_resolving_name = 0x1;
    const status_connecting = 0x4;
    const status_handle_closing = 0x800;
    const status_headers_available = 0x20000;
    const status_data_available = 0x40000;
    const status_read_complete = 0x80000;
    const status_request_error = 0x200000;
    const status_sendrequest_complete = 0x400000;
    const every_status = 0xffffffff;
    const error_insufficient_buffer = 122;
    const error_timeout = 12002;
    const error_name_not_resolved = 12007;
    const error_cannot_connect = 12029;
    const error_secure_failure = 12175;
};

/// WINHTTP_ASYNC_RESULT
const AsyncResult = extern struct { api: usize, code: u32 };

/// WINHTTP_CONNECTION_INFO; the two are SOCKADDR_STORAGE.
const ConnectionInfo = extern struct {
    size: u32 = 264,
    local: [128]u8 align(8) = @splat(0),
    remote: [128]u8 align(8) = @splat(0),

    comptime {
        std.debug.assert(@sizeOf(ConnectionInfo) == 264);
    }
};

/// The most of a body that one `Event.data` carries: it has to fit one reply to the page.
pub const piece_max = 32 * 1024;
/// The most header text an answer may have.
pub const headers_max = piece_max;
const redirects_max = 10;
/// Requests open at once, waiting or not.
pub const open_max = 16;

const connect_ms = 10_000;
const silence_ms = 30_000;

const gpa = std.heap.page_allocator;

pub const Options = struct {
    method: []const u8 = "GET",
    /// As `message.zig` has them.
    headers: []const u8 = "",
    body: []const u8 = "",
};

pub const Failure = enum { failed, denied, timed_out, name_not_resolved, no_connection, not_secure, too_large, too_many_redirects };

/// What [`Client.drain`] reports. The slices are good until it returns.
pub const Event = union(enum) {
    head: Head,
    /// The next piece after a [`Client.read`]; empty at the end, which closes the request.
    data: []const u8,
    /// Closes the request.
    failed: Failure,

    pub const Head = struct {
        status: u16,
        /// The status line, then `Name: value` lines, each ending in CRLF.
        headers: []const u8,
        /// The address that answered: the last one, after redirects.
        from: address.Address,
        redirected: bool,
    };
};

/// What WinHTTP's thread has to say, written once per thing asked of it.
const Signal = enum(u8) { none, head, data, failed };

/// One request to one address. Shared with WinHTTP's threads until its request handle has
/// closed, which is later than `WinHttpCloseHandle` returns: hence two owners.
const Hop = struct {
    connection: ?Handle = null,
    request: ?Handle = null,
    owners: std.atomic.Value(u32) = .init(1),
    /// Set by whoever closes `request`, the window's thread or `onStatus`.
    closed: std.atomic.Value(bool) = .init(false),
    signal: std.atomic.Value(Signal) = .init(.none),
    /// Written before `signal`: the error's code, or how much of `data` was filled.
    code: u32 = 0,
    got: u32 = 0,
    denied: bool = false,
    /// A name other than the address's was asked for: the proxy's. The proxy then resolves the
    /// address, and whom we connect to says nothing about it.
    through_proxy: bool = false,

    rules: []const address.Rule,
    wake: ?*const fn () void,
    to: address.Address = undefined,
    /// WinHTTP reads it while it sends.
    body: []u8 = &.{},
    to_buffer: [address.address_max]u8 = undefined,
    data: [piece_max]u8 = undefined,

    fn create(client: *const Client, rules: []const address.Rule) ?*Hop {
        const hop = gpa.create(Hop) catch return null;
        hop.* = .{ .rules = rules, .wake = client.wake };
        return hop;
    }

    /// The window's thread is done with it.
    fn close(hop: *Hop) void {
        const connection = hop.connection;
        if (hop.request) |request| {
            if (!hop.closed.swap(true, .acq_rel)) _ = WinHttpCloseHandle(request);
        }
        if (connection) |handle| _ = WinHttpCloseHandle(handle);
        hop.leave();
    }

    fn leave(hop: *Hop) void {
        if (hop.owners.fetchSub(1, .acq_rel) != 1) return;
        gpa.free(hop.body);
        gpa.destroy(hop);
    }

    fn say(hop: *Hop, signal: Signal) void {
        const wake = hop.wake;
        hop.signal.store(signal, .release);
        if (wake) |call| call();
    }

    fn fail(hop: *Hop, code: u32) void {
        hop.code = code;
        hop.say(.failed);
    }

    fn failure(hop: *const Hop) Failure {
        if (hop.denied) return .denied;
        return switch (hop.code) {
            c.error_timeout => .timed_out,
            c.error_name_not_resolved => .name_not_resolved,
            c.error_cannot_connect => .no_connection,
            c.error_secure_failure => .not_secure,
            else => .failed,
        };
    }

    /// Whether `peer` is one the scope lets this address be at. An address that is an IP one
    /// was judged as it was written.
    fn mayReach(hop: *const Hop, peer: address.Ip) bool {
        if (hop.to.ip != null or hop.through_proxy) return true;
        return address.allowsPeer(hop.rules, hop.to, peer);
    }
};

const Request = struct {
    number: u32,
    /// The method, headers and body, as they were asked for.
    arena: std.heap.ArenaAllocator,
    method: []const u8,
    headers: []const u8,
    body: []const u8,
    rules: []const address.Rule,
    hop: *Hop,
    redirects: u8 = 0,
    /// Nothing but the first address's origin was asked so far.
    same_origin: bool = true,
    /// Something is asked of WinHTTP: `drain` has an answer to wait for.
    waiting: bool = true,
};

pub const Client = struct {
    session: Handle,
    /// Called on WinHTTP's threads when `drain` has something to do.
    wake: ?*const fn () void,
    requests: [open_max]?*Request = @splat(null),
    last_number: u32 = 0,

    /// `agent`: the `User-Agent` of every request that does not bring its own.
    pub fn open(agent: []const u8, wake: ?*const fn () void) error{Failed}!Client {
        const wide = std.unicode.utf8ToUtf16LeAllocZ(gpa, agent) catch return error.Failed;
        defer gpa.free(wide);
        const session = WinHttpOpen(wide.ptr, c.access_automatic_proxy, null, null, c.flag_async) orelse return error.Failed;
        // Not on every Windows 10; without them answers come unpacked and over HTTP/1.1.
        setNumber(session, c.option_decompression, c.decompression_all) catch {};
        setNumber(session, c.option_enable_http_protocol, c.protocol_http2) catch {};
        return .{ .session = session, .wake = wake };
    }

    pub fn close(client: *Client) void {
        for (&client.requests) |*place| if (place.* != null) remove(place);
        _ = WinHttpCloseHandle(client.session);
    }

    /// Asks for `url` and returns the request's number, which `drain` reports the answer by.
    /// `rules` must outlive the client.
    pub fn send(client: *Client, rules: []const address.Rule, url: []const u8, options: Options) error{ Denied, Invalid, Busy, Failed }!u32 {
        if (!message.isMethod(options.method) or !message.areHeaders(options.headers)) return error.Invalid;
        const has_none = std.mem.eql(u8, options.method, "GET") or std.mem.eql(u8, options.method, "HEAD");
        if (has_none and options.body.len > 0) return error.Invalid;
        const place = for (&client.requests) |*place| {
            if (place.* == null) break place;
        } else return error.Busy;

        const hop = Hop.create(client, rules) orelse return error.Failed;
        errdefer hop.close();
        hop.to = address.parse(url, &hop.to_buffer) catch return error.Invalid;
        if (!address.allows(rules, hop.to)) return error.Denied;

        const request = gpa.create(Request) catch return error.Failed;
        errdefer gpa.destroy(request);
        var arena: std.heap.ArenaAllocator = .init(gpa);
        errdefer arena.deinit();
        const method = arena.allocator().dupe(u8, options.method) catch return error.Failed;
        const headers = arena.allocator().dupe(u8, options.headers) catch return error.Failed;
        const body = arena.allocator().dupe(u8, options.body) catch return error.Failed;
        client.last_number +%= 1;
        if (client.last_number == 0) client.last_number = 1;
        request.* = .{
            .number = client.last_number,
            .arena = arena,
            .method = method,
            .headers = headers,
            .body = body,
            .rules = rules,
            .hop = hop,
        };
        client.start(request) catch return if (hop.denied) error.Denied else error.Failed;
        place.* = request;
        return request.number;
    }

    /// Asks for the next piece of the body, once the head or the piece before has come.
    pub fn read(client: *Client, number: u32) error{Failed}!void {
        const request = (client.find(number) orelse return error.Failed).*.?;
        if (request.waiting) return error.Failed;
        request.waiting = true;
        const handle = request.hop.request orelse return error.Failed;
        // Answered like any other failure: by `drain`.
        if (WinHttpQueryDataAvailable(handle, null) == 0) request.hop.fail(GetLastError());
    }

    /// Ends the request; nothing more is reported of it.
    pub fn cancel(client: *Client, number: u32) void {
        remove(client.find(number) orelse return);
    }

    fn find(client: *Client, number: u32) ?*?*Request {
        for (&client.requests) |*place| {
            const request = place.* orelse continue;
            if (request.number == number) return place;
        }
        return null;
    }

    /// Reports what has come since the last turn. `report` must not call the client.
    pub fn drain(client: *Client, context: anytype, comptime report: fn (@TypeOf(context), u32, Event) void) void {
        for (&client.requests) |*place| {
            const request = place.* orelse continue;
            if (!request.waiting) continue;
            const event: Event = switch (request.hop.signal.swap(.none, .acquire)) {
                .none => continue,
                .failed => .{ .failed = request.hop.failure() },
                .data => .{ .data = request.hop.data[0..request.hop.got] },
                .head => client.onHead(request) orelse continue,
            };
            const over = switch (event) {
                .head => false,
                .data => |piece| piece.len == 0,
                .failed => true,
            };
            request.waiting = false;
            report(context, request.number, event);
            if (over) remove(place);
        }
    }

    /// The answer's head has come: what to report, or null when it was a redirect, followed.
    fn onHead(client: *Client, request: *Request) ?Event {
        const hop = request.hop;
        const handle = hop.request orelse return .{ .failed = .failed };
        // Again, now that there is a connection: it may be one that was open already, for which
        // no address was looked up. Nothing of the answer is shown then.
        if (peerOf(handle)) |peer| if (!hop.mayReach(peer)) return .{ .failed = .denied };

        var status: u32 = 0;
        var len: u32 = @sizeOf(u32);
        if (WinHttpQueryHeaders(handle, c.query_status_code | c.query_number, null, &status, &len, null) == 0) return .{ .failed = .failed };
        if (status > 999) return .{ .failed = .failed };
        if (message.isRedirect(@intCast(status))) {
            const location = queryText(handle, c.query_location, &hop.data) catch return .{ .failed = .too_large };
            if (location) |text| {
                client.follow(request, @intCast(status), text) catch |err| return .{ .failed = switch (err) {
                    error.Denied => .denied,
                    error.TooMany => .too_many_redirects,
                    error.Failed => .failed,
                } };
                return null;
            }
        }
        const found = queryText(handle, c.query_raw_headers_crlf, &hop.data) catch return .{ .failed = .too_large };
        const headers = found orelse return .{ .failed = .failed };
        return .{
            .head = .{
                .status = @intCast(status),
                // Without the empty line that ends them.
                .headers = if (std.mem.endsWith(u8, headers, "\r\n\r\n")) headers[0 .. headers.len - 2] else headers,
                .from = hop.to,
                .redirected = request.redirects > 0,
            },
        };
    }

    fn follow(client: *Client, request: *Request, status: u16, location: []const u8) error{ Denied, TooMany, Failed }!void {
        if (request.redirects == redirects_max) return error.TooMany;
        const before = request.hop;
        const next = Hop.create(client, request.rules) orelse return error.Failed;
        const found = address.follow(request.rules, before.to, location, &next.to_buffer) catch |err| {
            next.close();
            return if (err == error.Denied) error.Denied else error.Failed;
        };
        next.to = found.address;
        request.redirects += 1;
        request.same_origin = request.same_origin and found.same_origin;
        if (message.becomesGet(status, request.method)) {
            request.method = "GET";
            request.body = "";
        }
        // From here on the request's hop is the new one, started or not.
        request.hop = next;
        before.close();
        client.start(request) catch return if (next.denied) error.Denied else error.Failed;
    }

    /// Sends `request` to its hop's address.
    fn start(client: *Client, request: *Request) error{Failed}!void {
        const hop = request.hop;
        var arena: std.heap.ArenaAllocator = .init(gpa);
        defer arena.deinit();

        const v6 = if (hop.to.ip) |ip| ip == .v6 else false;
        const host = try wideOf(&arena, &.{ if (v6) "[" else "", hop.to.host, if (v6) "]" else "" });
        const connection = WinHttpConnect(client.session, host.ptr, hop.to.port, 0) orelse return error.Failed;
        hop.connection = connection;
        const secure: u32 = if (hop.to.scheme == .https) c.flag_secure else 0;
        const method = try wideOf(&arena, &.{request.method});
        const target = try wideOf(&arena, &.{hop.to.target});
        const handle = WinHttpOpenRequest(connection, method.ptr, target.ptr, null, null, null, secure | c.flag_escape_disable) orelse return error.Failed;
        hop.request = handle;

        // The address first, then the callback: from there on closing the handle ends in
        // `status_handle_closing`, and WinHTTP's threads are an owner until then.
        const context: usize = @intFromPtr(hop);
        if (WinHttpSetOption(handle, c.option_context_value, &context, @sizeOf(usize)) == 0) return error.Failed;
        _ = hop.owners.fetchAdd(1, .monotonic);
        // INVALID_CALLBACK, all bits set, is a refusal; null is "none was set before".
        if (@intFromPtr(WinHttpSetStatusCallback(handle, &onStatus, c.every_status, 0)) == std.math.maxInt(usize)) {
            hop.leave();
            return error.Failed;
        }

        // Required: without the first the scope is not asked, without the others the user's
        // system account or an earlier visit could show in a request.
        try setNumber(handle, c.option_disable_feature, c.disable_redirects | c.disable_cookies | c.disable_authentication);
        if (WinHttpSetTimeouts(handle, connect_ms, connect_ms, silence_ms, silence_ms) == 0) return error.Failed;

        var lines: message.Lines = .{ .rest = request.headers };
        while (lines.next()) |line| {
            if (!message.goesAlong(line.name, request.same_origin, request.body.len > 0)) continue;
            const wide = try wideOf(&arena, &.{line.whole});
            if (WinHttpAddRequestHeaders(handle, wide.ptr, @intCast(wide.len), c.addreq_add | c.addreq_replace) == 0) return error.Failed;
        }
        hop.body = gpa.dupe(u8, request.body) catch return error.Failed;
        const len: u32 = @intCast(hop.body.len);
        if (WinHttpSendRequest(handle, null, 0, if (len > 0) hop.body.ptr else null, len, len, context) == 0) return error.Failed;
    }
};

fn remove(place: *?*Request) void {
    const request = place.* orelse return;
    place.* = null;
    request.hop.close();
    request.arena.deinit();
    gpa.destroy(request);
}

fn setNumber(handle: Handle, option: u32, value: u32) error{Failed}!void {
    if (WinHttpSetOption(handle, option, &value, @sizeOf(u32)) == 0) return error.Failed;
}

fn wideOf(arena: *std.heap.ArenaAllocator, parts: []const []const u8) error{Failed}![:0]const u16 {
    const text = std.mem.concat(arena.allocator(), u8, parts) catch return error.Failed;
    return std.unicode.utf8ToUtf16LeAllocZ(arena.allocator(), text) catch return error.Failed;
}

/// A header's text in `out`; null when the answer has none.
fn queryText(handle: Handle, level: u32, out: []u8) error{TooLarge}!?[]const u8 {
    var wide: [headers_max / 2]u16 = undefined;
    var len: u32 = @sizeOf(@TypeOf(wide));
    if (WinHttpQueryHeaders(handle, level, null, &wide, &len, null) == 0)
        return if (GetLastError() == c.error_insufficient_buffer) error.TooLarge else null;
    const units = wide[0 .. len / 2];
    if (std.unicode.calcWtf8Len(units) > out.len) return error.TooLarge;
    return out[0..std.unicode.wtf16LeToWtf8(out, units)];
}

/// Who is at the other end of the connection; null when Windows does not say.
fn peerOf(handle: Handle) ?address.Ip {
    var info: ConnectionInfo = .{};
    var len: u32 = @sizeOf(ConnectionInfo);
    if (WinHttpQueryOption(handle, c.option_connection_info, &info, &len) == 0) return null;
    return switch (std.mem.readInt(u16, info.remote[0..2], .little)) {
        2 => .{ .v4 = info.remote[4..8].* }, // AF_INET
        23 => .{ .v6 = info.remote[8..24].* }, // AF_INET6
        else => null,
    };
}

/// On a thread of WinHTTP's, or inside one of the calls above.
fn onStatus(handle: Handle, context: usize, status: u32, info: ?*anyopaque, len: u32) callconv(.winapi) void {
    if (context == 0) return;
    const hop: *Hop = @ptrFromInt(context);
    switch (status) {
        c.status_resolving_name => {
            var buffer: [256]u8 = undefined;
            // A name that is not plain text counts as the address's own, and is checked.
            const name = asciiOf(info, &buffer) orelse return;
            hop.through_proxy = !std.ascii.eqlIgnoreCase(name, hop.to.host);
        },
        c.status_connecting => {
            var buffer: [128]u8 = undefined;
            const peer = if (asciiOf(info, &buffer)) |text| address.parseIp(text) else null;
            // An address that cannot be read is not one that was checked.
            if (if (peer) |ip| hop.mayReach(ip) else hop.to.ip != null or hop.through_proxy) return;
            hop.denied = true;
            if (hop.closed.swap(true, .acq_rel)) return;
            hop.say(.failed);
            // Last: once it is said, only WinHTTP's own share keeps the hop, until this closes.
            _ = WinHttpCloseHandle(handle);
        },
        c.status_sendrequest_complete => {
            if (WinHttpReceiveResponse(handle, null) == 0) hop.fail(GetLastError());
        },
        c.status_headers_available => hop.say(.head),
        c.status_data_available => {
            const available: *align(1) const u32 = @ptrCast(info orelse return hop.fail(0));
            if (available.* == 0) {
                hop.got = 0;
                return hop.say(.data);
            }
            if (WinHttpReadData(handle, &hop.data, @min(available.*, piece_max), null) == 0) hop.fail(GetLastError());
        },
        c.status_read_complete => {
            hop.got = len;
            hop.say(.data);
        },
        c.status_request_error => {
            const result: *align(1) const AsyncResult = @ptrCast(info orelse return hop.fail(0));
            hop.fail(result.code);
        },
        c.status_handle_closing => hop.leave(),
        else => {},
    }
}

/// A wide text WinHTTP hands over, when it is ASCII and fits.
fn asciiOf(info: ?*anyopaque, buffer: []u8) ?[]const u8 {
    const wide: [*:0]align(1) const u16 = @ptrCast(info orelse return null);
    var len: usize = 0;
    while (wide[len] != 0) : (len += 1) {
        if (len == buffer.len or wide[len] > 0x7e) return null;
        buffer[len] = @intCast(wide[len]);
    }
    return buffer[0..len];
}
