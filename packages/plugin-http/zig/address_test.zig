//! Ways around the scope of `address.zig`, and that each is closed. The two tables of forms
//! hold what the page's own `new URL()` makes of the same text.

const std = @import("std");
const address = @import("address.zig");

const testing = std.testing;
const Address = address.Address;

/// The address as one text, IPv6 without its short form.
fn write(found: Address, buffer: []u8) ![]const u8 {
    const v6 = if (found.ip) |ip| ip == .v6 else false;
    const usual: u16 = if (found.scheme == .https) 443 else 80;
    const open = if (v6) "[" else "";
    const close = if (v6) "]" else "";
    if (found.port == usual)
        return std.fmt.bufPrint(buffer, "{s}://{s}{s}{s}{s}", .{ @tagName(found.scheme), open, found.host, close, found.target });
    return std.fmt.bufPrint(buffer, "{s}://{s}{s}{s}:{d}{s}", .{ @tagName(found.scheme), open, found.host, close, found.port, found.target });
}

const forms = [_][2][]const u8{
    .{ "https://example.com", "https://example.com/" },
    .{ "HTTPS://EXAMPLE.com:443/A?B=c#d", "https://example.com/A?B=c" },
    .{ "http://example.com:443/", "http://example.com:443/" },
    .{ "https://example.com:", "https://example.com/" },
    .{ "https://example.com?q", "https://example.com/?q" },
    .{ "https://example.com#f", "https://example.com/" },
    .{ "https://example.com/a/./b/../c", "https://example.com/a/c" },
    .{ "https://example.com/a/b/..", "https://example.com/a/" },
    .{ "https://example.com/a/.", "https://example.com/a/" },
    .{ "https://example.com/../../a", "https://example.com/a" },
    .{ "https://example.com/a/%2e%2E/b", "https://example.com/b" },
    .{ "https://example.com/a/.%2e/b", "https://example.com/b" },
    .{ "https://example.com/a/.../b", "https://example.com/a/.../b" },
    .{ "https://example.com/a//..", "https://example.com/a/" },
    .{ "https://example.com/a//b", "https://example.com/a//b" },
    .{ "https://example.com\\a\\..\\b", "https://example.com/b" },
    .{ "https://example.com/a b?c d", "https://example.com/a%20b?c%20d" },
    .{ "https://example.com/haber/ş?ş='", "https://example.com/haber/%C5%9F?%C5%9F=%27" },
    .{ "https://example.com/a%2Fb", "https://example.com/a%2Fb" },
    .{ "http://127.1/", "http://127.0.0.1/" },
    .{ "http://2130706433/", "http://127.0.0.1/" },
    .{ "http://0x7f.0.0.1/", "http://127.0.0.1/" },
    .{ "http://0177.0.0.01/", "http://127.0.0.1/" },
    .{ "http://0x7F000001/", "http://127.0.0.1/" },
    .{ "http://127.0.0.1./", "http://127.0.0.1/" },
    .{ "http://192.168.257/", "http://192.168.1.1/" },
    .{ "http://0/", "http://0.0.0.0/" },
};

test "one form for every spelling of an address" {
    var buffer: [512]u8 = undefined;
    var text: [512]u8 = undefined;
    for (forms) |form| {
        const found = try address.parse(form[0], &buffer);
        try testing.expectEqualStrings(form[1], try write(found, &text));
    }
}

const redirects = [_][3][]const u8{
    .{ "https://a.example/x/y?q", "z", "https://a.example/x/z" },
    .{ "https://a.example/x/y?q", "/z", "https://a.example/z" },
    .{ "https://a.example/x/y?q", "../../z", "https://a.example/z" },
    .{ "https://a.example/x/y?q", "?r", "https://a.example/x/y?r" },
    .{ "https://a.example/x/y?q", "#f", "https://a.example/x/y?q" },
    .{ "https://a.example/x/y?q", ".", "https://a.example/x/" },
    .{ "https://a.example/", "z", "https://a.example/z" },
    .{ "https://a.example:8443/x", "/z", "https://a.example:8443/z" },
    .{ "https://a.example/x", "//b.example/z", "https://b.example/z" },
    .{ "https://a.example/x", "/\\b.example/z", "https://b.example/z" },
    .{ "https://a.example/x", "\\\\b.example", "https://b.example/" },
    .{ "https://a.example/x", "http://b.example", "http://b.example/" },
};

test "a Location is read against the address that answered" {
    var first: [512]u8 = undefined;
    var second: [512]u8 = undefined;
    var text: [512]u8 = undefined;
    for (redirects) |case| {
        const base = try address.parse(case[0], &first);
        const found = try address.resolve(base, case[1], &second);
        try testing.expectEqualStrings(case[2], try write(found, &text));
    }
}

test "what is not an address of a site is refused" {
    var buffer: [512]u8 = undefined;
    for ([_][]const u8{
        "",
        "example.com",
        "//example.com",
        "file:///etc/passwd",
        "javascript:alert(1)",
        "https:example.com",
        "https:/example.com",
        "https:///example.com",
        "https://",
        "https://user@example.com",
        "https://api.example.com@evil.example",
        "https://api.example.com:443@evil.example",
        "https://exa%6dple.com",
        "https://örnek.example",
        "https://a..example",
        "https://.example",
        "https://example.com:0",
        "https://example.com:65536",
        "https://example.com:+80",
        "https://example.com:8_0",
        "https://example.com/\r\nHost: evil.example",
        "https://example.com/a?\x00",
        "http://127.0.0.256",
        "http://08.0.0.1",
        "http://1.2.3.4.5",
        "http://4294967296",
        "http://example.1",
        "http://[::1",
        "http://[::1]x",
        "http://[fe80::1%25eth0]",
        "http://[:1:2:3:4:5:6:7]",
        "http://[1::2::3]",
        "http://[1:2:3:4:5:6:7]",
        "http://[1:2:3:4:5:6:7:8:9]",
        "http://[1:2:3:4::5:6:7:8]",
        "http://[::127.1]",
        "http://[1:]",
    }) |text| {
        testing.expectError(error.Invalid, address.parse(text, &buffer)) catch |err| {
            std.debug.print("not refused: {s}\n", .{text});
            return err;
        };
    }
    var small: [16]u8 = undefined;
    try testing.expectError(error.TooLong, address.parse("https://example.com/long", &small));
}

test "IPv6 addresses are read whole" {
    var buffer: [512]u8 = undefined;
    for ([_][2][]const u8{
        .{ "http://[::1]/", "0:0:0:0:0:0:0:1" },
        .{ "http://[::]/", "0:0:0:0:0:0:0:0" },
        .{ "http://[2001:DB8::a:b]:80/", "2001:db8:0:0:0:0:a:b" },
        .{ "http://[1:2:3:4:5:6:7::]/", "1:2:3:4:5:6:7:0" },
        .{ "http://[::ffff:127.0.0.1]/", "0:0:0:0:0:ffff:7f00:1" },
    }) |case| try testing.expectEqualStrings(case[1], (try address.parse(case[0], &buffer)).host);
}

test "the system's own spelling of an address" {
    try testing.expectEqual(address.Ip{ .v4 = .{ 127, 0, 0, 1 } }, address.parseIp("127.0.0.1").?);
    try testing.expect(!address.parseIp("fe80::1%12").?.isPublic());
    try testing.expect(!address.parseIp("[::1]").?.isPublic());
    try testing.expect(address.parseIp("2606:4700::1111").?.isPublic());
    for ([_][]const u8{ "", "localhost", "127.1", "1.2.3.4.5" }) |text| try testing.expect(address.parseIp(text) == null);
}

fn opened(rules: []const address.Rule, text: []const u8) !bool {
    var buffer: [512]u8 = undefined;
    return address.allows(rules, try address.parse(text, &buffer));
}

fn expectOpen(rules: []const address.Rule, open: bool, texts: []const []const u8) !void {
    for (texts) |text| {
        if (try opened(rules, text) != open) {
            std.debug.print("should be {s}: {s}\n", .{ if (open) "open" else "closed", text });
            return error.TestUnexpectedResult;
        }
    }
}

test "an empty scope opens nothing" {
    try expectOpen(&.{}, false, &.{ "https://example.com", "http://localhost" });
}

test "a named site is open with its scheme and port, and no other" {
    const rules = comptime address.scope(&.{"https://api.example.com"});
    try expectOpen(rules, true, &.{ "https://api.example.com/a?b", "https://API.example.com:443", "https://api.example.com./" });
    try expectOpen(rules, false, &.{
        "http://api.example.com",
        "https://api.example.com:8443",
        "https://example.com",
        "https://x.api.example.com",
        "https://api.example.com.evil.example",
        "https://api-example.com",
    });
    try expectOpen(comptime address.scope(&.{"https://api.example.com:8443"}), false, &.{"https://api.example.com"});
}

test "a path opens itself and what is below it" {
    const rules = comptime address.scope(&.{"https://example.org/feeds"});
    try expectOpen(rules, true, &.{ "https://example.org/feeds", "https://example.org/feeds?a=/../", "https://example.org/feeds/a", "https://example.org/x/../feeds/a" });
    try expectOpen(rules, false, &.{
        "https://example.org/",
        "https://example.org/feeds-old",
        "https://example.org/Feeds",
        "https://example.org/feeds/../admin",
        "https://example.org/feeds/%2e%2e/admin",
        "https://example.org/feeds\\..\\admin",
        "https://example.org/feeds/..%2Fadmin",
        "https://example.org/feeds/..%5cadmin",
    });
}

test "a star before a name opens the names below it" {
    const rules = comptime address.scope(&.{"https://*.example.org"});
    try expectOpen(rules, true, &.{ "https://a.example.org", "https://a.b.example.org" });
    try expectOpen(rules, false, &.{ "https://example.org", "https://evilexample.org", "https://a.example.org.evil.example" });
}

test "a star alone opens the internet and not this network" {
    const rules = comptime address.scope(&.{ "https://*", "http://*" });
    try expectOpen(rules, true, &.{ "https://example.com/feed", "http://example.com", "https://8.8.8.8", "http://[2606:4700::1111]" });
    try expectOpen(rules, false, &.{
        "http://localhost",
        "http://LOCALHOST.",
        "http://app.localhost",
        "http://router",
        "http://printer.local",
        "http://metadata.google.internal",
        "http://127.0.0.1",
        "http://127.1",
        "http://2130706433",
        "http://0x7f.1",
        "http://0",
        "http://10.0.0.1",
        "http://100.64.0.1",
        "http://169.254.169.254",
        "http://172.16.0.1",
        "http://172.31.255.255",
        "http://192.168.1.1",
        "http://224.0.0.1",
        "http://255.255.255.255",
        "http://[::1]",
        "http://[::]",
        "http://[::ffff:127.0.0.1]",
        "http://[::ffff:7f00:1]",
        "http://[::127.0.0.1]",
        "http://[64:ff9b::10.0.0.1]",
        "http://[2002:7f00:1::]",
        "http://[2001:0:1::1]",
        "http://[fe80::1]",
        "http://[fd00::1]",
        "http://[ff02::1]",
    });
    try expectOpen(rules, true, &.{ "http://172.32.0.1", "http://100.128.0.1", "http://[::ffff:8.8.8.8]", "http://[64:ff9b::8.8.8.8]" });
}

test "this network is open to an entry that names the host" {
    const rules = comptime address.scope(&.{ "http://localhost:3000", "http://192.168.1.5", "http://[::1]:3000" });
    try expectOpen(rules, true, &.{ "http://localhost:3000/a", "http://192.168.1.5", "http://[0:0::1]:3000" });
    try expectOpen(rules, false, &.{ "http://localhost", "http://127.0.0.1:3000", "http://192.168.1.6" });
}

test "a public name that resolves to this network is not connected to" {
    var buffer: [512]u8 = undefined;
    const home: address.Ip = .{ .v4 = .{ 192, 168, 1, 1 } };
    const out_there: address.Ip = .{ .v4 = .{ 93, 184, 215, 14 } };
    const found = try address.parse("https://news.example.com/feed", &buffer);
    for ([_][]const address.Rule{
        comptime address.scope(&.{"https://*"}),
        comptime address.scope(&.{"https://*.example.com"}),
    }) |rules| {
        try testing.expect(address.allowsPeer(rules, found, out_there));
        try testing.expect(!address.allowsPeer(rules, found, home));
    }
    // Named by the developer: a company's own server may well be there.
    const named = comptime address.scope(&.{"https://news.example.com"});
    try testing.expect(address.allowsPeer(named, found, home));
    try testing.expect(!address.allowsPeer(comptime address.scope(&.{"https://other.example.com"}), found, out_there));
}

test "every redirect is checked against the scope" {
    var first: [512]u8 = undefined;
    var second: [512]u8 = undefined;
    const rules = comptime address.scope(&.{ "https://a.example", "http://a.example", "https://b.example" });
    const from = try address.parse("https://a.example/x", &first);
    try testing.expect((try address.follow(rules, from, "/y", &second)).same_origin);
    try testing.expect(!(try address.follow(rules, from, "https://b.example/", &second)).same_origin);
    for ([_][]const u8{
        "https://evil.example/",
        "//evil.example/",
        "/\\evil.example/",
        "http://a.example/x", // in the scope, but without encryption
        "http://127.0.0.1/",
        "https://a.example:8443/",
    }) |location| try testing.expectError(error.Denied, address.follow(rules, from, location, &second));
    for ([_][]const u8{ "", "file:///etc/passwd", "https://a.example@evil.example/", "///evil.example" }) |location|
        try testing.expectError(error.Invalid, address.follow(rules, from, location, &second));

    const plain = try address.parse("http://a.example/x", &first);
    try testing.expect(!(try address.follow(rules, plain, "https://a.example/x", &second)).same_origin);
}

test "a scope entry that is not in its one form is refused" {
    const Case = struct { []const u8, address.RuleError };
    for ([_]Case{
        .{ "", error.Scheme },
        .{ "example.com", error.Scheme },
        .{ "HTTPS://example.com", error.Scheme },
        .{ "ftp://example.com", error.Scheme },
        .{ "https://", error.Host },
        .{ "https://Example.com", error.Host },
        .{ "https://example.com.", error.Host },
        .{ "https://user@example.com", error.Host },
        .{ "https://example.com?q", error.Host },
        .{ "https://örnek.example", error.Host },
        .{ "http://127.1", error.Host },
        .{ "https://*:x", error.Host },
        .{ "https://a.*.example", error.Wildcard },
        .{ "https://*example.com", error.Wildcard },
        .{ "http://*.0.0.1", error.Wildcard },
        .{ "https://*.com", error.Local },
        .{ "http://*.localhost", error.Local },
        .{ "http://*.home.arpa", error.Local },
        .{ "https://example.com/a?b", error.Path },
        .{ "https://example.com/a#b", error.Path },
        .{ "https://example.com/*", error.Path },
        .{ "https://example.com/a/../b", error.Path },
        .{ "https://example.com/a b", error.Path },
        .{ "https://example.com/a%2fb", error.Path },
    }) |case| {
        testing.expectError(case[1], address.parseRule(case[0])) catch |err| {
            std.debug.print("scope entry: {s}\n", .{case[0]});
            return err;
        };
    }
    try testing.expectEqualStrings("/feeds", (try address.parseRule("https://example.com/feeds/")).path);
    try testing.expectEqualStrings("", (try address.parseRule("https://example.com/")).path);
}
