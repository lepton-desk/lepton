//! Brings WebView2 up in a window, and the message loop that waits for it: the
//! environment and the controller arrive through completion handlers on the window's
//! thread (`view.zig`).

const std = @import("std");
const wv = @import("c.zig");
const c = wv.c;
const runtime = @import("runtime.zig");

pub const Error = error{ OldWindows, NoRuntime, NoWindow, Com, Environment, Controller, Timeout };

/// How long `open` waits for the engine before giving up.
const start_timeout_ms = 30_000;

var version_text: [64]u8 = undefined;
var version_len: usize = 0;

/// "WebView2 <version>", once a view has opened.
pub fn loadedBackend() ?[]const u8 {
    if (version_len == 0) return null;
    return version_text[0..version_len];
}

/// Dispatches every message waiting; never sleeps. True when there was one.
pub fn pump() bool {
    var message: c.MSG = undefined;
    var any = false;
    while (c.PeekMessageW(&message, null, 0, 0, c.PM_REMOVE) != 0) {
        any = true;
        _ = c.TranslateMessage(&message);
        _ = c.DispatchMessageW(&message);
    }
    return any;
}

/// Sleeps until a message arrives, dispatches it and whatever else is waiting.
pub fn pumpBlocking() bool {
    var message: c.MSG = undefined;
    if (c.GetMessageW(&message, null, 0, 0) <= 0) return false;
    _ = c.TranslateMessage(&message);
    _ = c.DispatchMessageW(&message);
    _ = pump();
    return true;
}

// --- start-up handlers --------------------------------------------------------------------

const Startup = struct {
    environment: ?*c.ICoreWebView2Environment = null,
    controller: ?*c.ICoreWebView2Controller = null,
    failed: ?c.HRESULT = null,
    script: ?c.HRESULT = null,
};
pub var startup: Startup = .{};

fn environmentReady(
    _: [*c]c.ICoreWebView2CreateCoreWebView2EnvironmentCompletedHandler,
    hr: c.HRESULT,
    environment: [*c]c.ICoreWebView2Environment,
) callconv(.winapi) c.HRESULT {
    if (!wv.ok(hr) or environment == null) {
        startup.failed = hr;
        return c.S_OK;
    }
    _ = environment.*.lpVtbl.*.AddRef.?(environment);
    startup.environment = environment;
    return c.S_OK;
}

fn controllerReady(
    _: [*c]c.ICoreWebView2CreateCoreWebView2ControllerCompletedHandler,
    hr: c.HRESULT,
    controller: [*c]c.ICoreWebView2Controller,
) callconv(.winapi) c.HRESULT {
    if (!wv.ok(hr) or controller == null) {
        startup.failed = hr;
        return c.S_OK;
    }
    _ = controller.*.lpVtbl.*.AddRef.?(controller);
    startup.controller = controller;
    return c.S_OK;
}

const EnvironmentDone = wv.Handler(
    c.ICoreWebView2CreateCoreWebView2EnvironmentCompletedHandler,
    c.ICoreWebView2CreateCoreWebView2EnvironmentCompletedHandlerVtbl,
    &c.IID_ICoreWebView2CreateCoreWebView2EnvironmentCompletedHandler,
    environmentReady,
);
const ControllerDone = wv.Handler(
    c.ICoreWebView2CreateCoreWebView2ControllerCompletedHandler,
    c.ICoreWebView2CreateCoreWebView2ControllerCompletedHandlerVtbl,
    &c.IID_ICoreWebView2CreateCoreWebView2ControllerCompletedHandler,
    controllerReady,
);
var environment_done = EnvironmentDone.make();
var controller_done = ControllerDone.make();

/// Runs the message loop until `done` says so, the start-up failed, or time ran out.
pub fn waitFor(comptime done: fn () bool) Error!void {
    const deadline = c.GetTickCount64() + start_timeout_ms;
    const timer = c.SetTimer(null, 0, 100, null);
    defer _ = c.KillTimer(null, timer);
    while (!done()) {
        if (startup.failed != null) return error.Environment;
        if (c.GetTickCount64() > deadline) return error.Timeout;
        if (!pumpBlocking()) return error.Environment;
    }
}

fn environmentArrived() bool {
    return startup.environment != null;
}

fn controllerArrived() bool {
    return startup.controller != null;
}

pub fn scriptArrived() bool {
    return startup.script != null;
}

/// The engine in a window: what `View.open` starts and, should its browser process end,
/// `View.rebuild` starts again.
pub const Engine = struct {
    environment: *c.ICoreWebView2Environment,
    controller: *c.ICoreWebView2Controller,
    webview: *c.ICoreWebView2,

    pub fn start(hwnd: c.HWND, folder: ?[*:0]const u16) Error!Engine {
        var dir_buffer: [c.MAX_PATH]u16 = undefined;
        const dir = runtime.directory(&dir_buffer) orelse return error.NoRuntime;
        const create = runtime.load(dir) orelse return error.NoRuntime;
        var version: [96]u8 = undefined;
        const named = std.fmt.bufPrint(&version_text, "WebView2 {s}", .{runtime.version(dir, &version)}) catch "WebView2";
        version_len = named.len;

        startup = .{};
        if (!wv.ok(create(true, 0, folder, null, &environment_done))) return error.Environment;
        try waitFor(environmentArrived);
        const environment = startup.environment.?;
        errdefer _ = environment.lpVtbl.*.Release.?(environment);

        if (!wv.ok(environment.lpVtbl.*.CreateCoreWebView2Controller.?(environment, hwnd, &controller_done))) return error.Controller;
        waitFor(controllerArrived) catch return error.Controller;
        const controller = startup.controller.?;
        errdefer _ = controller.lpVtbl.*.Release.?(controller);

        var core: [*c]c.ICoreWebView2 = null;
        if (!wv.ok(controller.lpVtbl.*.get_CoreWebView2.?(controller, &core)) or core == null) return error.Controller;
        return .{ .environment = environment, .controller = controller, .webview = core };
    }

    pub fn release(self: Engine) void {
        _ = self.controller.lpVtbl.*.Close.?(self.controller);
        _ = self.webview.lpVtbl.*.Release.?(self.webview);
        _ = self.controller.lpVtbl.*.Release.?(self.controller);
        _ = self.environment.lpVtbl.*.Release.?(self.environment);
    }
};
