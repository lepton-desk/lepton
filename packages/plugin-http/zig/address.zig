//! Which addresses `@lepton-desk/plugin-http` may reach: the scope of `lepton.config.json`
//! → `"plugins": { "http": { "scope": ["https://api.example.com"] } }`, and the one form an
//! address is brought to before it is compared with it. No network here.
//!
//! What is compared is what is connected to: a request is made from the `Address` this file
//! returns (host, port, target), never from the text it was read from. Two readers that
//! disagree about one text is how a check like this is passed by.
//!
//! The forms are those of the WHATWG URL standard, which the page's own `URL` follows, except
//! that some texts it repairs are refused: a user name, a `%` or a character outside ASCII in
//! the host (`URL` has turned such a name into punycode before it gets here), control
//! characters, and a missing or a third slash before the host.

const std = @import("std");

pub const Error = error{ Invalid, TooLong };

/// Room for an address: what the caller hands `parse`, `resolve` and `follow`.
pub const address_max = 8 * 1024;

pub const Scheme = enum {
    http,
    https,

    fn port(scheme: Scheme) u16 {
        return switch (scheme) {
            .http => 80,
            .https => 443,
        };
    }
};

pub const Ip = union(enum) {
    v4: [4]u8,
    v6: [16]u8,

    /// Whether the address is one of the internet's. Not this machine, the network it is on,
    /// or a range set aside for anything else. An IPv6 address that carries an IPv4 one is
    /// judged by that.
    pub fn isPublic(ip: Ip) bool {
        switch (ip) {
            .v4 => |b| return switch (b[0]) {
                0, 10, 127, 224...255 => false,
                100 => b[1] & 0xc0 != 64, // 100.64/10, a provider's own network
                169 => b[1] != 254,
                172 => b[1] & 0xf0 != 16,
                192 => b[1] != 168 and !(b[1] == 0 and (b[2] == 0 or b[2] == 2)),
                198 => b[1] & 0xfe != 18 and !(b[1] == 51 and b[2] == 100),
                203 => !(b[1] == 0 and b[2] == 113),
                else => true,
            },
            .v6 => |b| {
                const mapped = [_]u8{ 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0xff, 0xff };
                const translated = [_]u8{ 0, 0x64, 0xff, 0x9b, 0, 0, 0, 0, 0, 0, 0, 0 }; // NAT64
                if (std.mem.eql(u8, b[0..12], &mapped) or std.mem.eql(u8, b[0..12], &translated))
                    return isPublic(.{ .v4 = b[12..16].* });
                if (b[0] & 0xe0 != 0x20) return false; // only 2000::/3 is given out
                if (b[0] == 0x20 and b[1] == 0x02) return isPublic(.{ .v4 = b[2..6].* }); // 6to4
                if (b[0] == 0x20 and b[1] == 0x01) {
                    if (b[2] == 0 and b[3] == 0) return false; // Teredo
                    if (b[2] == 0x0d and b[3] == 0xb8) return false; // for documentation
                }
                return !(b[0] == 0x3f and b[1] == 0xff and b[2] & 0xf0 == 0); // the same
            },
        }
    }
};

/// An address in its one form. The slices are in the buffer it was read into.
pub const Address = struct {
    scheme: Scheme,
    /// Lower case, without a final dot; an IP address as its numbers, IPv6 without brackets.
    host: []const u8,
    /// Set when `host` is an IP address.
    ip: ?Ip,
    port: u16,
    /// The path and the query, as the request line has them. Starts with `/`.
    target: []const u8,
    path_len: usize,

    pub fn path(address: Address) []const u8 {
        return address.target[0..address.path_len];
    }

    pub fn sameOrigin(a: Address, b: Address) bool {
        return a.scheme == b.scheme and a.port == b.port and std.mem.eql(u8, a.host, b.host);
    }

    fn looksPublic(address: Address) bool {
        return if (address.ip) |ip| ip.isPublic() else !isLocalName(address.host);
    }
};

/// Names that are this machine or its network whatever they resolve to. A name with one part
/// is completed by the network it is asked in (`router`).
fn isLocalName(name: []const u8) bool {
    if (std.mem.indexOfScalar(u8, name, '.') == null) return true;
    for ([_][]const u8{ "localhost", "local", "internal", "lan", "home.arpa" }) |last| {
        if (std.mem.eql(u8, name, last) or isBelow(name, last)) return true;
    }
    return false;
}

fn isBelow(name: []const u8, parent: []const u8) bool {
    return name.len > parent.len + 1 and std.mem.endsWith(u8, name, parent) and name[name.len - parent.len - 1] == '.';
}

/// What is being written into the caller's buffer.
const Out = struct {
    buffer: []u8,
    len: usize = 0,

    fn byte(out: *Out, c: u8) Error!void {
        if (out.len == out.buffer.len) return error.TooLong;
        out.buffer[out.len] = c;
        out.len += 1;
    }

    fn bytes(out: *Out, text: []const u8) Error!void {
        for (text) |c| try out.byte(c);
    }

    fn print(out: *Out, comptime format: []const u8, arguments: anytype) Error!void {
        const written = std.fmt.bufPrint(out.buffer[out.len..], format, arguments) catch return error.TooLong;
        out.len += written.len;
    }

    /// `c` as it is, or as `%XX` when it is not ASCII or one of `special`.
    fn encoded(out: *Out, c: u8, special: []const u8) Error!void {
        if (c < 0x20 or c == 0x7f) return error.Invalid;
        if (c < 0x80 and std.mem.indexOfScalar(u8, special, c) == null) return out.byte(c);
        const digits = "0123456789ABCDEF";
        try out.byte('%');
        try out.byte(digits[c >> 4]);
        try out.byte(digits[c & 0xf]);
    }
};

/// Reads an absolute `http` or `https` address into `buffer`.
pub fn parse(text: []const u8, buffer: []u8) Error!Address {
    var out: Out = .{ .buffer = buffer };
    const found = try splitScheme(text) orelse return error.Invalid;
    return absolute(found, &out);
}

/// Reads what a `Location` header says, against the address that answered with it. `buffer`
/// must not be the one `base` is in.
pub fn resolve(base: Address, location: []const u8, buffer: []u8) Error!Address {
    var out: Out = .{ .buffer = buffer };
    const text = std.mem.trim(u8, location, " \t");
    if (text.len == 0) return error.Invalid;
    if (try splitScheme(text)) |found| return absolute(found, &out);
    if (text.len >= 2 and isSlash(text[0]) and isSlash(text[1])) return fromAuthority(base.scheme, text[2..], &out);

    const start = out.len;
    try out.bytes(base.host);
    const authority: Authority = .{ .host = out.buffer[start..out.len], .ip = base.ip, .port = base.port };
    const parts = Parts.of(text);
    const base_path = base.path();
    if (parts.path.len == 0) {
        // `?page=2`, or only a fragment, which keeps the query too.
        const at = out.len;
        try out.bytes(base_path);
        const path_len = out.len - at;
        if (parts.query) |query| try writeQuery(query, &out) else try out.bytes(base.target[base.path_len..]);
        return make(base.scheme, authority, out.buffer[at..out.len], path_len);
    }
    const directory = if (isSlash(parts.path[0])) "" else base_path[0 .. std.mem.lastIndexOfScalar(u8, base_path, '/') orelse 0];
    return withTarget(base.scheme, authority, directory, parts, &out);
}

const Found = struct { scheme: Scheme, rest: []const u8 };

/// The scheme and what follows its colon; null when the text has none. Any scheme but the two
/// is refused.
fn splitScheme(text: []const u8) Error!?Found {
    for (text, 0..) |c, i| {
        if (c == ':' and i > 0) {
            if (std.ascii.eqlIgnoreCase(text[0..i], "https")) return .{ .scheme = .https, .rest = text[i + 1 ..] };
            if (std.ascii.eqlIgnoreCase(text[0..i], "http")) return .{ .scheme = .http, .rest = text[i + 1 ..] };
            return error.Invalid;
        }
        const allowed = std.ascii.isAlphabetic(c) or (i > 0 and (std.ascii.isDigit(c) or c == '+' or c == '-' or c == '.'));
        if (!allowed) return null;
    }
    return null;
}

fn isSlash(c: u8) bool {
    return c == '/' or c == '\\';
}

/// A path and a query, without the fragment, which is never sent.
const Parts = struct {
    path: []const u8,
    query: ?[]const u8,

    fn of(text: []const u8) Parts {
        const sent = text[0 .. std.mem.indexOfScalar(u8, text, '#') orelse text.len];
        const mark = std.mem.indexOfScalar(u8, sent, '?') orelse return .{ .path = sent, .query = null };
        return .{ .path = sent[0..mark], .query = sent[mark + 1 ..] };
    }
};

fn absolute(found: Found, out: *Out) Error!Address {
    if (!std.mem.startsWith(u8, found.rest, "//")) return error.Invalid;
    return fromAuthority(found.scheme, found.rest[2..], out);
}

fn fromAuthority(scheme: Scheme, text: []const u8, out: *Out) Error!Address {
    const end = std.mem.indexOfAny(u8, text, "/\\?#") orelse text.len;
    const authority = try parseAuthority(text[0..end], scheme, out);
    return withTarget(scheme, authority, "", .of(text[end..]), out);
}

fn withTarget(scheme: Scheme, authority: Authority, directory: []const u8, parts: Parts, out: *Out) Error!Address {
    const at = out.len;
    try writePath(parts.path, directory, out);
    const path_len = out.len - at;
    if (parts.query) |query| try writeQuery(query, out);
    return make(scheme, authority, out.buffer[at..out.len], path_len);
}

fn make(scheme: Scheme, authority: Authority, target: []const u8, path_len: usize) Address {
    return .{
        .scheme = scheme,
        .host = authority.host,
        .ip = authority.ip,
        .port = authority.port,
        .target = target,
        .path_len = path_len,
    };
}

fn writeQuery(query: []const u8, out: *Out) Error!void {
    try out.byte('?');
    for (query) |c| try out.encoded(c, " \"<>'");
}

/// Writes `text` below `directory` (already in its form, without a final slash), with `.` and
/// `..` worked out. `..` stops at the root.
fn writePath(text: []const u8, directory: []const u8, out: *Out) Error!void {
    const root = out.len;
    try out.bytes(directory);
    var at: usize = if (text.len > 0 and isSlash(text[0])) 1 else 0;
    while (true) {
        const end = std.mem.indexOfAnyPos(u8, text, at, "/\\") orelse text.len;
        const word = text[at..end];
        const last = end == text.len;
        switch (dots(word)) {
            0 => {
                try out.byte('/');
                for (word) |c| try out.encoded(c, " \"<>^`{}");
            },
            1 => if (last) try out.byte('/'),
            else => {
                if (std.mem.lastIndexOfScalar(u8, out.buffer[root..out.len], '/')) |slash| out.len = root + slash;
                if (last) try out.byte('/');
            },
        }
        if (last) return;
        at = end + 1;
    }
}

/// 1 for `.`, 2 for `..`, 0 for any other word; a dot may be written `%2e`.
fn dots(word: []const u8) u2 {
    var count: u2 = 0;
    var rest = word;
    while (rest.len > 0) {
        if (count == 2) return 0;
        if (rest[0] == '.') {
            rest = rest[1..];
        } else if (rest.len >= 3 and std.ascii.eqlIgnoreCase(rest[0..3], "%2e")) {
            rest = rest[3..];
        } else return 0;
        count += 1;
    }
    return count;
}

const Authority = struct { host: []const u8, ip: ?Ip, port: u16 };

fn parseAuthority(text: []const u8, scheme: Scheme, out: *Out) Error!Authority {
    const start = out.len;
    if (text.len > 0 and text[0] == '[') {
        const end = std.mem.indexOfScalar(u8, text, ']') orelse return error.Invalid;
        const v6 = parseV6(text[1..end]) orelse return error.Invalid;
        const port = try parsePort(text[end + 1 ..], scheme);
        for (0..8) |i| {
            if (i > 0) try out.byte(':');
            try out.print("{x}", .{@as(u16, v6[2 * i]) << 8 | v6[2 * i + 1]});
        }
        return .{ .host = out.buffer[start..out.len], .ip = .{ .v6 = v6 }, .port = port };
    }

    const colon = std.mem.indexOfScalar(u8, text, ':') orelse text.len;
    const port = try parsePort(text[colon..], scheme);
    var name = text[0..colon];
    if (std.mem.endsWith(u8, name, ".")) name = name[0 .. name.len - 1];
    if (name.len == 0 or name.len > 253) return error.Invalid;
    var last: []const u8 = "";
    var labels = std.mem.splitScalar(u8, name, '.');
    while (labels.next()) |label| {
        if (label.len == 0 or label.len > 63) return error.Invalid;
        // An `@` (a user name), a `%` and anything outside ASCII end here.
        for (label) |c| if (!std.ascii.isAlphanumeric(c) and c != '-' and c != '_') return error.Invalid;
        last = label;
    }
    // A name whose last part is a number is an IPv4 address, in any of its spellings.
    if (parseNumber(last) != .none) {
        const v4 = parseV4(name) orelse return error.Invalid;
        try out.print("{d}.{d}.{d}.{d}", .{ v4[0], v4[1], v4[2], v4[3] });
        return .{ .host = out.buffer[start..out.len], .ip = .{ .v4 = v4 }, .port = port };
    }
    for (name) |c| try out.byte(std.ascii.toLower(c));
    return .{ .host = out.buffer[start..out.len], .ip = null, .port = port };
}

/// `:8443`, or the scheme's own for nothing and for a bare `:`.
fn parsePort(text: []const u8, scheme: Scheme) Error!u16 {
    if (text.len == 0) return scheme.port();
    if (text[0] != ':' or text.len > 6) return error.Invalid;
    if (text.len == 1) return scheme.port();
    var value: u32 = 0;
    for (text[1..]) |c| {
        if (!std.ascii.isDigit(c)) return error.Invalid;
        value = value * 10 + (c - '0');
    }
    if (value == 0 or value > 65535) return error.Invalid;
    return @intCast(value);
}

const Number = union(enum) {
    none,
    /// Meant as a number, but too large or with a digit its base does not have (`08`).
    bad,
    value: u32,
};

/// One part of an IPv4 address: decimal, `0x` hexadecimal or `0` octal.
fn parseNumber(text: []const u8) Number {
    const hex = text.len >= 2 and text[0] == '0' and (text[1] == 'x' or text[1] == 'X');
    const octal = !hex and text.len >= 2 and text[0] == '0';
    const digits = if (hex) text[2..] else text;
    for (digits) |c| {
        if (if (hex) !std.ascii.isHex(c) else !std.ascii.isDigit(c)) return .none;
    }
    if (text.len == 0) return .none;
    const base: u8 = if (hex) 16 else if (octal) 8 else 10;
    var value: u64 = 0;
    for (digits) |c| {
        value = value * base + (std.fmt.charToDigit(c, base) catch return .bad);
        if (value > std.math.maxInt(u32)) return .bad;
    }
    return .{ .value = @intCast(value) };
}

/// `127.0.0.1`, and what else means it: `127.1`, `0x7f.0.0.1`, `2130706433`. The last part
/// fills every byte that is left.
fn parseV4(name: []const u8) ?[4]u8 {
    var parts = std.mem.splitScalar(u8, name, '.');
    var whole: u32 = 0;
    var count: usize = 0;
    while (parts.next()) |part| {
        if (count == 4) return null;
        const value = switch (parseNumber(part)) {
            .value => |number| number,
            .none, .bad => return null,
        };
        const left: u64 = @as(u64, 1) << @intCast(8 * (4 - count));
        if (parts.peek() == null) {
            if (value >= left) return null;
            whole |= value;
        } else {
            if (value > 255 or count == 3) return null;
            whole |= value << @intCast(8 * (3 - count));
        }
        count += 1;
    }
    var bytes: [4]u8 = undefined;
    std.mem.writeInt(u32, &bytes, whole, .big);
    return bytes;
}

/// An IP address as the system writes one it connects to. A zone (`%12`) says which network
/// card, not whom.
pub fn parseIp(text: []const u8) ?Ip {
    const whole = std.mem.trim(u8, text, "[]");
    const plain = whole[0 .. std.mem.indexOfScalar(u8, whole, '%') orelse whole.len];
    if (parseDotted(plain)) |v4| return .{ .v4 = v4 };
    return if (parseV6(plain)) |v6| .{ .v6 = v6 } else null;
}

/// An IPv6 address without its brackets. A zone (`%eth0`) is refused: it names a network card.
fn parseV6(text: []const u8) ?[16]u8 {
    var groups: [8]u16 = @splat(0);
    var count: usize = 0;
    var gap: ?usize = null;
    var at: usize = 0;
    if (text.len < 2) return null;
    if (text[0] == ':') {
        if (text[1] != ':') return null;
        gap = 0;
        at = 2;
    }
    while (at < text.len) {
        if (count == 8) return null;
        const end = std.mem.indexOfScalarPos(u8, text, at, ':') orelse text.len;
        const piece = text[at..end];
        if (std.mem.indexOfScalar(u8, piece, '.') != null) {
            // `::ffff:127.0.0.1`: only at the end, and only in its plain spelling.
            if (end != text.len or count > 6) return null;
            const v4 = parseDotted(piece) orelse return null;
            groups[count] = @as(u16, v4[0]) << 8 | v4[1];
            groups[count + 1] = @as(u16, v4[2]) << 8 | v4[3];
            count += 2;
            break;
        }
        if (piece.len == 0 or piece.len > 4) return null;
        for (piece) |c| groups[count] = groups[count] * 16 + (std.fmt.charToDigit(c, 16) catch return null);
        count += 1;
        if (end == text.len) break;
        at = end + 1;
        if (at == text.len) return null;
        if (text[at] == ':') {
            if (gap != null) return null;
            gap = count;
            at += 1;
        }
    }
    if (gap == null and count != 8) return null;
    if (gap != null and count == 8) return null;
    const head = gap orelse 8;
    var bytes: [16]u8 = @splat(0);
    for (0..count) |i| {
        const to = if (i < head) i else 8 - count + i;
        bytes[2 * to] = @intCast(groups[i] >> 8);
        bytes[2 * to + 1] = @intCast(groups[i] & 0xff);
    }
    return bytes;
}

fn parseDotted(text: []const u8) ?[4]u8 {
    var bytes: [4]u8 = undefined;
    var count: usize = 0;
    var parts = std.mem.splitScalar(u8, text, '.');
    while (parts.next()) |part| {
        if (count == 4 or part.len == 0 or part.len > 3) return null;
        if (part.len > 1 and part[0] == '0') return null;
        var value: u32 = 0;
        for (part) |c| {
            if (!std.ascii.isDigit(c)) return null;
            value = value * 10 + (c - '0');
        }
        if (value > 255) return null;
        bytes[count] = @intCast(value);
        count += 1;
    }
    return if (count == 4) bytes else null;
}

/// One entry of the scope.
pub const Rule = struct {
    scheme: Scheme,
    host: Host,
    port: u16,
    /// Without a final slash; empty for the whole site.
    path: []const u8,

    pub const Host = union(enum) {
        /// `*`: every site of the internet, and nothing of this network.
        any,
        /// `*.example.org`: the names below it, not itself.
        below: []const u8,
        name: []const u8,
        ip: Ip,
    };

    fn matches(rule: Rule, address: Address) bool {
        if (rule.scheme != address.scheme or rule.port != address.port) return false;
        const host = switch (rule.host) {
            .any => true,
            .below => |parent| address.ip == null and isBelow(address.host, parent),
            .name => |name| address.ip == null and std.mem.eql(u8, address.host, name),
            .ip => |ip| if (address.ip) |other| std.meta.eql(ip, other) else false,
        };
        return host and rule.opensPath(address.path());
    }

    fn opensPath(rule: Rule, path: []const u8) bool {
        if (rule.path.len == 0) return true;
        // Some servers take `/feeds/..%2fadmin` for `/admin`.
        if (hasEncodedSlash(path)) return false;
        if (!std.mem.startsWith(u8, path, rule.path)) return false;
        return path.len == rule.path.len or path[rule.path.len] == '/';
    }

    /// Whether the developer named this host, rather than a set it is in.
    fn isExact(rule: Rule) bool {
        return switch (rule.host) {
            .any, .below => false,
            .name, .ip => true,
        };
    }
};

fn hasEncodedSlash(path: []const u8) bool {
    var rest = path;
    while (std.mem.indexOfScalar(u8, rest, '%')) |at| {
        rest = rest[at + 1 ..];
        if (rest.len < 2) return false;
        if (std.ascii.eqlIgnoreCase(rest[0..2], "2f") or std.ascii.eqlIgnoreCase(rest[0..2], "5c")) return true;
    }
    return false;
}

/// Whether the scope opens `address`, before anything is connected to. This machine and its
/// network are open only to an entry that names the host: no `*` reaches them.
pub fn allows(rules: []const Rule, address: Address) bool {
    return opens(rules, address, address.looksPublic());
}

/// Whether `peer`, which the address's name resolved to, may be connected to: a public name
/// can be pointed at `127.0.0.1` by whoever owns it.
pub fn allowsPeer(rules: []const Rule, address: Address, peer: Ip) bool {
    return opens(rules, address, address.looksPublic() and peer.isPublic());
}

fn opens(rules: []const Rule, address: Address, public: bool) bool {
    for (rules) |rule| {
        if ((public or rule.isExact()) and rule.matches(address)) return true;
    }
    return false;
}

pub const Hop = struct {
    address: Address,
    /// False once the redirect leaves the origin: `Authorization` and `Cookie` stay behind.
    /// A caller that follows several must not send them again later.
    same_origin: bool,
};

/// Where a redirect leads, or why it is not followed: outside the scope, or from `https` down
/// to `http`. `buffer` must not be the one `from` is in.
pub fn follow(rules: []const Rule, from: Address, location: []const u8, buffer: []u8) (Error || error{Denied})!Hop {
    const to = try resolve(from, location, buffer);
    if (from.scheme == .https and to.scheme == .http) return error.Denied;
    if (!allows(rules, to)) return error.Denied;
    return .{ .address = to, .same_origin = from.sameOrigin(to) };
}

pub const RuleError = error{ Scheme, Host, Wildcard, Local, Path };

/// Reads one scope entry. It must already be in its one form, so that what the developer reads
/// in the file is what is compared. The rule's slices are in `text`.
pub fn parseRule(text: []const u8) RuleError!Rule {
    const scheme: Scheme = if (std.mem.startsWith(u8, text, "https://")) .https else if (std.mem.startsWith(u8, text, "http://")) .http else return error.Scheme;
    const rest = text[@tagName(scheme).len + 3 ..];
    const slash = std.mem.indexOfScalar(u8, rest, '/') orelse rest.len;
    const authority = rest[0..slash];
    const path = try rulePath(rest[slash..]);

    if (std.mem.eql(u8, authority, "*") or std.mem.startsWith(u8, authority, "*:")) {
        const port = parsePort(authority[1..], scheme) catch return error.Host;
        return .{ .scheme = scheme, .host = .any, .port = port, .path = path };
    }
    const wild = std.mem.startsWith(u8, authority, "*.");
    const named = if (wild) authority[2..] else authority;
    if (std.mem.indexOfScalar(u8, named, '*') != null) return error.Wildcard;

    var buffer: [256]u8 = undefined;
    var out: Out = .{ .buffer = &buffer };
    const found = parseAuthority(named, scheme, &out) catch return error.Host;
    if (wild and found.ip != null) return error.Wildcard;
    const v6 = named[0] == '[';
    const name = named[0 .. std.mem.indexOfScalar(u8, named, ':') orelse named.len];
    if (!v6 and !std.mem.eql(u8, name, found.host)) return error.Host;
    if (found.ip) |ip| return .{ .scheme = scheme, .host = .{ .ip = ip }, .port = found.port, .path = path };
    // Would open nothing: no `*` reaches this network. Also `*.com`, which is not one owner's.
    if (wild and isLocalName(name)) return error.Local;
    return .{ .scheme = scheme, .host = if (wild) .{ .below = name } else .{ .name = name }, .port = found.port, .path = path };
}

fn rulePath(text: []const u8) RuleError![]const u8 {
    if (text.len == 0) return text;
    if (std.mem.indexOfAny(u8, text, "?#*") != null or hasEncodedSlash(text)) return error.Path;
    var buffer: [512]u8 = undefined;
    var out: Out = .{ .buffer = &buffer };
    writePath(text, "", &out) catch return error.Path;
    if (!std.mem.eql(u8, text, buffer[0..out.len])) return error.Path;
    return if (text[text.len - 1] == '/') text[0 .. text.len - 1] else text;
}

/// The scope, read at compile time: a mistyped entry is a build error rather than an address
/// that silently stays closed.
pub fn scope(comptime texts: []const []const u8) []const Rule {
    comptime {
        @setEvalBranchQuota(100_000 * (texts.len + 1));
        var rules: []const Rule = &.{};
        for (texts) |text| {
            const rule = parseRule(text) catch |err| @compileError("http scope \"" ++ text ++ "\": " ++ switch (err) {
                error.Scheme => "must start with https:// (or http://, for an address without encryption)",
                error.Host => "the host must be written as it is compared: lower case, no user name, no final dot, letters outside ASCII as punycode (xn--), an IP address as plain numbers",
                error.Wildcard => "\"*\" stands for a whole host (https://*) or for the names below one (https://*.example.org)",
                error.Local => "\"*\" opens no address of this computer or its network; name the host",
                error.Path => "the path must be plain: no \"?\", \"#\", \"*\", \"..\" or %2f, and spaces as %20",
            });
            rules = rules ++ .{rule};
        }
        return rules;
    }
}

test {
    _ = @import("address_test.zig");
}
