//! What a request may say, and what of it goes along when a redirect is followed. The same on
//! every system; no network here.
//!
//! Headers are one text, `Name: value` lines that each end in CRLF: what the page sends and
//! what the system's library takes.

const std = @import("std");

/// The methods `fetch` has. Upper case: `fetch` has made `get` into `GET` by then.
pub fn isMethod(text: []const u8) bool {
    if (text.len == 0 or text.len > 32) return false;
    for (text) |c| if (!isToken(c)) return false;
    for ([_][]const u8{ "CONNECT", "TRACE", "TRACK" }) |refused| {
        if (std.ascii.eqlIgnoreCase(text, refused)) return false;
    }
    return true;
}

fn isToken(c: u8) bool {
    return std.ascii.isAlphanumeric(c) or std.mem.indexOfScalar(u8, "!#$%&'*+-.^_`|~", c) != null;
}

pub const Line = struct {
    name: []const u8,
    /// The line with its CRLF.
    whole: []const u8,
};

pub const Lines = struct {
    rest: []const u8,

    /// Null at the end, and at a line that is not one: `areHeaders` tells the two apart.
    pub fn next(lines: *Lines) ?Line {
        const end = std.mem.indexOf(u8, lines.rest, "\r\n") orelse return null;
        const colon = std.mem.indexOfScalar(u8, lines.rest[0..end], ':') orelse return null;
        defer lines.rest = lines.rest[end + 2 ..];
        return .{ .name = lines.rest[0..colon], .whole = lines.rest[0 .. end + 2] };
    }
};

/// What the library or the connection says by itself: a page that could write these would
/// decide where one request ends and the next begins, or which site is asked.
const not_the_pages = [_][]const u8{
    "connection", "content-length", "expect", "host", "keep-alive", "te", "trailer", "transfer-encoding", "upgrade",
};

/// Whether `text` is header lines and nothing else, none of them one the page may not set.
pub fn areHeaders(text: []const u8) bool {
    var lines: Lines = .{ .rest = text };
    while (lines.next()) |line| {
        if (line.name.len == 0) return false;
        for (line.name) |c| if (!isToken(c)) return false;
        for (line.whole[line.name.len + 1 .. line.whole.len - 2]) |c| {
            if (c != '\t' and (c < 0x20 or c > 0x7e)) return false;
        }
        for (not_the_pages) |name| if (std.ascii.eqlIgnoreCase(line.name, name)) return false;
        if (std.ascii.startsWithIgnoreCase(line.name, "proxy-")) return false;
    }
    return lines.rest.len == 0;
}

pub fn isRedirect(status: u16) bool {
    return switch (status) {
        301, 302, 303, 307, 308 => true,
        else => false,
    };
}

/// Whether the request becomes a `GET` without its body, as browsers do it.
pub fn becomesGet(status: u16, method: []const u8) bool {
    return switch (status) {
        301, 302 => std.mem.eql(u8, method, "POST"),
        303 => !std.mem.eql(u8, method, "GET") and !std.mem.eql(u8, method, "HEAD"),
        else => false,
    };
}

/// Whether a header goes along: not what says who the user is once another origin was asked,
/// nor what describes a body that is no longer sent.
pub fn goesAlong(name: []const u8, same_origin: bool, has_body: bool) bool {
    if (!same_origin) {
        for ([_][]const u8{ "authorization", "cookie" }) |secret| {
            if (std.ascii.eqlIgnoreCase(name, secret)) return false;
        }
    }
    return has_body or !std.ascii.startsWithIgnoreCase(name, "content-");
}

const testing = std.testing;

test "methods" {
    for ([_][]const u8{ "GET", "POST", "PATCH", "PROPFIND" }) |method| try testing.expect(isMethod(method));
    for ([_][]const u8{ "", "GET /", "GET\r\n", "CONNECT", "trace", "TRACK" }) |method| try testing.expect(!isMethod(method));
}

test "headers are lines, and none of them the connection's" {
    for ([_][]const u8{
        "",
        "Accept: text/html\r\n",
        "accept:*/*\r\nAuthorization: Bearer a:b\r\nX-Empty:\r\n",
    }) |text| try testing.expect(areHeaders(text));
    for ([_][]const u8{
        "Accept: text/html",
        "Accept: a\r\nno colon\r\n",
        "Accept: a\nHost: evil.example\r\n",
        "Accept: a\r\n\r\nGET /admin\r\n",
        "Accept : a\r\n",
        ": a\r\n",
        "Accept: \x00\r\n",
        "Accept: ş\r\n",
        "Host: evil.example\r\n",
        "Transfer-Encoding: chunked\r\n",
        "Content-Length: 5\r\n",
        "Proxy-Authorization: Basic a\r\n",
    }) |text| {
        if (areHeaders(text)) {
            std.debug.print("not refused: {s}\n", .{text});
            return error.TestUnexpectedResult;
        }
    }
    var lines: Lines = .{ .rest = "A: 1\r\nB: 2\r\n" };
    try testing.expectEqualStrings("A", lines.next().?.name);
    try testing.expectEqualStrings("B: 2\r\n", lines.next().?.whole);
    try testing.expect(lines.next() == null);
}

test "what goes along with a redirect" {
    try testing.expect(becomesGet(301, "POST") and becomesGet(302, "POST") and becomesGet(303, "PUT"));
    try testing.expect(!becomesGet(301, "PUT") and !becomesGet(303, "HEAD") and !becomesGet(307, "POST") and !becomesGet(308, "POST"));
    try testing.expect(goesAlong("Authorization", true, true) and !goesAlong("Authorization", false, true));
    try testing.expect(!goesAlong("COOKIE", false, true) and goesAlong("Accept", false, false));
    try testing.expect(goesAlong("Content-Type", false, true) and !goesAlong("Content-Type", true, false));
}
