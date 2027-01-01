//! `http_windows.zig` against a real server on this machine: `node ../test/server.mjs <command>`
//! starts it and runs these. `outside.example.com` has to lead to 127.0.0.1, by a line in the
//! hosts file: a public name that leads to this network.

const std = @import("std");
const address = @import("address.zig");
const http = @import("http_windows.zig");

const testing = std.testing;

extern "kernel32" fn Sleep(milliseconds: u32) callconv(.winapi) void;

const here = "http://127.0.0.1:47631";
const rules = address.scope(&.{ here, "http://127.0.0.1:47632/open" });

var woken: std.atomic.Value(u32) = .init(0);

fn wake() void {
    _ = woken.fetchAdd(1, .monotonic);
}

/// What came back for one request.
const Answer = struct {
    number: u32 = 0,
    status: u16 = 0,
    headers_buffer: [8 * 1024]u8 = undefined,
    headers_len: usize = 0,
    from_buffer: [256]u8 = undefined,
    from_len: usize = 0,
    redirected: bool = false,
    body_buffer: [300 * 1024]u8 = undefined,
    body_len: usize = 0,
    failed: ?http.Failure = null,
    ended: bool = false,
    /// The head or a piece has come: the next may be asked for.
    ready: bool = false,

    fn note(answer: *Answer, number: u32, event: http.Event) void {
        if (number != answer.number) return;
        switch (event) {
            .head => |head| {
                answer.status = head.status;
                answer.redirected = head.redirected;
                answer.headers_len = head.headers.len;
                @memcpy(answer.headers_buffer[0..head.headers.len], head.headers);
                answer.from_len = head.from.target.len;
                @memcpy(answer.from_buffer[0..head.from.target.len], head.from.target);
                answer.ready = true;
            },
            .data => |piece| {
                @memcpy(answer.body_buffer[answer.body_len..][0..piece.len], piece);
                answer.body_len += piece.len;
                answer.ended = piece.len == 0;
                answer.ready = piece.len > 0;
            },
            .failed => |failure| answer.failed = failure,
        }
    }

    fn body(answer: *const Answer) []const u8 {
        return answer.body_buffer[0..answer.body_len];
    }

    fn headers(answer: *const Answer) []const u8 {
        return answer.headers_buffer[0..answer.headers_len];
    }

    fn has(answer: *const Answer, text: []const u8) bool {
        return std.mem.indexOf(u8, answer.body(), text) != null;
    }
};

/// Too large for the stack.
var last: Answer = .{};

fn waitForMore(client: *http.Client) !void {
    for (0..2000) |_| {
        client.drain(&last, Answer.note);
        if (last.ready or last.ended or last.failed != null) return;
        Sleep(5);
    }
    return error.NothingCame;
}

fn ask(client: *http.Client, scope: []const address.Rule, url: []const u8, options: http.Options) !*Answer {
    last = .{};
    last.number = try client.send(scope, url, options);
    while (true) {
        try waitForMore(client);
        if (last.ended or last.failed != null) return &last;
        last.ready = false;
        try client.read(last.number);
    }
}

fn newClient() !http.Client {
    return http.Client.open("ci-app/1.2.3", &wake);
}

/// How many requests the server has had for `path`.
fn hits(client: *http.Client, comptime path: []const u8) !u32 {
    const answer = try ask(client, rules, here ++ "/hits?" ++ path, .{});
    return std.fmt.parseInt(u32, answer.body(), 10);
}

test "an answer comes with its status, headers and body, and wakes the loop" {
    var client = try newClient();
    defer client.close();
    woken.store(0, .monotonic);
    const answer = try ask(&client, rules, here ++ "/hello?a=b", .{});
    try testing.expectEqual(@as(?http.Failure, null), answer.failed);
    try testing.expectEqual(@as(u16, 201), answer.status);
    try testing.expectEqualStrings("hello", answer.body());
    try testing.expect(std.mem.startsWith(u8, answer.headers(), "HTTP/1.1 201"));
    try testing.expect(std.mem.indexOf(u8, answer.headers(), "\r\nX-Test: one\r\n") != null);
    try testing.expect(!std.mem.endsWith(u8, answer.headers(), "\r\n\r\n"));
    try testing.expectEqualStrings("/hello?a=b", answer.from_buffer[0..answer.from_len]);
    try testing.expect(!answer.redirected);
    try testing.expect(woken.load(.monotonic) >= 2);
}

test "the request arrives as it was asked for" {
    var client = try newClient();
    defer client.close();
    const answer = try ask(&client, rules, here ++ "/echo/%C5%9F%2F?q=%20", .{
        .method = "PUT",
        .headers = "Content-Type: text/plain\r\nAuthorization: Bearer x\r\n",
        .body = "the body",
    });
    try testing.expect(answer.has("PUT /echo/%C5%9F%2F?q=%20\n"));
    try testing.expect(answer.has("content-type: text/plain\n"));
    try testing.expect(answer.has("authorization: Bearer x\n"));
    try testing.expect(answer.has("user-agent: ci-app/1.2.3\n"));
    try testing.expect(answer.has("content-length: 8\n"));
    try testing.expect(answer.has("\n\nthe body"));
}

test "a body larger than one piece comes whole, and a packed one unpacked" {
    var client = try newClient();
    defer client.close();
    const large = try ask(&client, rules, here ++ "/large", .{});
    try testing.expectEqual(@as(usize, 200_000), large.body_len);
    for (large.body(), 0..) |byte, i| try testing.expectEqual(@as(u8, @intCast('a' + i % 26)), byte);
    const packed_ = try ask(&client, rules, here ++ "/gzip", .{});
    try testing.expectEqualStrings("unpacked", packed_.body());
    const none = try ask(&client, rules, here ++ "/none", .{});
    try testing.expectEqual(@as(u16, 204), none.status);
    try testing.expectEqual(@as(usize, 0), none.body_len);
}

test "no cookie is kept" {
    var client = try newClient();
    defer client.close();
    _ = try ask(&client, rules, here ++ "/hello", .{}); // sets one
    const answer = try ask(&client, rules, here ++ "/echo", .{});
    try testing.expect(!answer.has("cookie:"));
}

test "a redirect inside the scope is followed, without what it must not carry" {
    var client = try newClient();
    defer client.close();
    const secrets = "Authorization: Bearer x\r\nCookie: a=b\r\nAccept: text/plain\r\n";
    const near = try ask(&client, rules, here ++ "/go/302?/echo", .{ .headers = secrets });
    try testing.expect(near.redirected);
    try testing.expectEqualStrings("/echo", near.from_buffer[0..near.from_len]);
    try testing.expect(near.has("authorization: Bearer x\n") and near.has("cookie: a=b\n"));

    const far = try ask(&client, rules, here ++ "/go/302?http://127.0.0.1:47632/open/echo", .{ .headers = secrets });
    try testing.expectEqual(@as(u16, 200), far.status);
    try testing.expect(!far.has("authorization:") and !far.has("cookie:") and far.has("accept: text/plain\n"));

    // There and back again: what was left behind stays there.
    const back = try ask(&client, rules, here ++ "/go/302?http://127.0.0.1:47632/open/go/302?" ++ here ++ "/echo", .{ .headers = secrets });
    try testing.expect(back.has("GET /echo\n") and !back.has("authorization:"));

    const posted: http.Options = .{ .method = "POST", .headers = "Content-Type: text/plain\r\n", .body = "sent" };
    const get = try ask(&client, rules, here ++ "/go/303?/echo", posted);
    try testing.expect(get.has("GET /echo\n") and !get.has("content-type:") and !get.has("sent"));
    const post = try ask(&client, rules, here ++ "/go/307?/echo", posted);
    try testing.expect(post.has("POST /echo\n") and post.has("content-type: text/plain\n") and post.has("\n\nsent"));
}

test "a redirect out of the scope is not followed, and not asked for" {
    var client = try newClient();
    defer client.close();
    const answer = try ask(&client, rules, here ++ "/go/302?http://127.0.0.1:47632/closed", .{});
    try testing.expectEqual(http.Failure.denied, answer.failed.?);
    try testing.expectEqual(@as(u16, 0), answer.status);
    try testing.expectEqual(@as(u32, 0), try hits(&client, "/closed"));

    const loop = try ask(&client, rules, here ++ "/loop", .{});
    try testing.expectEqual(http.Failure.too_many_redirects, loop.failed.?);
    try testing.expectEqual(@as(u32, 11), try hits(&client, "/loop"));
}

test "a public name that leads to this network is not connected to" {
    var client = try newClient();
    defer client.close();
    const url = "http://outside.example.com:47631/inside";
    const wide = comptime address.scope(&.{"http://*:47631"});
    const answer = try ask(&client, wide, url, .{});
    try testing.expectEqual(http.Failure.denied, answer.failed.?);
    try testing.expectEqual(@as(u32, 0), try hits(&client, "/inside"));

    // The same name, when the developer wrote it: this also shows that the name does lead
    // here, without which the check above would pass for nothing.
    const named = comptime address.scope(&.{"http://outside.example.com:47631"});
    try testing.expectEqual(@as(u16, 200), (try ask(&client, named, url, .{})).status);

    // A connection that is open by now is no way in either.
    const again = try ask(&client, wide, url, .{});
    try testing.expectEqual(http.Failure.denied, again.failed.?);
    try testing.expectEqual(@as(u16, 0), again.status);
}

test "what is refused before anything is sent" {
    var client = try newClient();
    defer client.close();
    try testing.expectError(error.Denied, client.send(rules, "http://127.0.0.1:47632/closed", .{}));
    try testing.expectError(error.Denied, client.send(&.{}, here ++ "/hello", .{}));
    try testing.expectError(error.Invalid, client.send(rules, "file:///c:/windows/win.ini", .{}));
    try testing.expectError(error.Invalid, client.send(rules, here, .{ .method = "TRACE" }));
    try testing.expectError(error.Invalid, client.send(rules, here, .{ .headers = "Host: evil.example\r\n" }));
    try testing.expectError(error.Invalid, client.send(rules, here, .{ .body = "a GET has none" }));
    try testing.expectError(error.Failed, client.read(7));
    client.cancel(7);
}

test "no one there, and no such name" {
    var client = try newClient();
    defer client.close();
    const nobody = try ask(&client, comptime address.scope(&.{"http://127.0.0.1:47639"}), "http://127.0.0.1:47639/", .{});
    try testing.expectEqual(http.Failure.no_connection, nobody.failed.?);
    const unnamed = try ask(&client, comptime address.scope(&.{"http://no-such-name.invalid"}), "http://no-such-name.invalid/", .{});
    try testing.expectEqual(http.Failure.name_not_resolved, unnamed.failed.?);
}

test "a cancelled request ends its connection, and a piece comes before the whole is there" {
    var client = try newClient();
    defer client.close();
    last = .{};
    last.number = try client.send(rules, here ++ "/slow", .{});
    try waitForMore(&client);
    try testing.expectEqual(@as(u16, 200), last.status);
    last.ready = false;
    try client.read(last.number);
    try testing.expectError(error.Failed, client.read(last.number)); // one at a time
    try waitForMore(&client);
    try testing.expectEqualStrings("first", last.body());
    last.ready = false;
    try client.read(last.number); // nothing more comes
    const number = last.number;
    client.cancel(number);
    try testing.expectError(error.Failed, client.read(number));

    // The server sees it go.
    for (0..100) |_| {
        if (try hits(&client, "gone") == 1) return;
        Sleep(20);
    }
    return error.StillConnected;
}

test "there is an end to how many are open at once" {
    var client = try newClient();
    defer client.close();
    var numbers: [http.open_max]u32 = undefined;
    for (&numbers) |*number| number.* = try client.send(rules, here ++ "/slow", .{});
    try testing.expectError(error.Busy, client.send(rules, here ++ "/hello", .{}));
    client.cancel(numbers[3]);
    try testing.expectEqualStrings("hello", (try ask(&client, rules, here ++ "/hello", .{})).body());
    // The rest are open still when the client closes.
}
