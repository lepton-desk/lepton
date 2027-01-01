//! A WebView2 view in a Win32 window: Windows' counterpart of `wpe_view.zig`.
//!
//! The same surface the template's `main.zig` drives on Linux — `open`, `resized`, `map`,
//! `setTitle`, `startBridge`, `watchClose`, `injectTransport`, `load`, `close`, the
//! `bridge` and the `closed` flag — so one entry point runs on both engines.
//!
//! ## The core's origin
//!
//! WebKit takes a custom scheme (`lepton://`); WebView2 registers schemes only through
//! environment options this loader-free start does not pass. The page is instead served
//! from `http://lepton.localhost/`: requests to that host are filtered
//! (`AddWebResourceRequestedFilter`) and answered by the bridge, so nothing reaches the
//! network. `*.localhost` is a secure context in Chromium and never resolves off the
//! machine (RFC 6761), and `transport.core_origin` names it on Windows.
//!
//! ## Start-up
//!
//! The environment and the controller arrive through completion handlers on the window's
//! thread. `open` runs the message loop until both have (or one failed), so the caller
//! gets a ready view the way `wpe_view.open` returns one — the same shape, measured to
//! take ~0.8 s warm on this machine (`webview2-check`).

const std = @import("std");
const builtin = @import("builtin");
const wv = @import("c.zig");
const c = wv.c;
const W = wv.W;
const window = @import("../../../window/windows/window.zig");
const taskbar = @import("../../../window/windows/taskbar.zig");
const taskbar_state_mod = @import("../taskbar.zig");
const names = @import("../../../window/title.zig");
const request = @import("request.zig");
const bridge_mod = @import("../bridge.zig");
const transport = @import("../transport.zig");
const events = @import("../events.zig");
const invoke = @import("../invoke.zig");
const features = @import("../features.zig");
const permissions = @import("permissions.zig");
const downloads = @import("downloads.zig");
const context_menu = @import("context_menu.zig");
const shared_menu = @import("../context_menu.zig");
const console = @import("console.zig");
const notifications = @import("notifications.zig");
const popup = @import("popup.zig");
const start = @import("start.zig");
const Engine = start.Engine;
const recovery = @import("../recovery.zig");
const chrome_mod = @import("chrome.zig");

pub const Error = start.Error;

/// The host the page and the core share (`http://lepton.localhost/`).
pub const host = "lepton.localhost";

// --- the process's engine state ------------------------------------------------------------

var data_directory: [c.MAX_PATH:0]u16 = undefined;
var data_set = false;

/// Where the web data goes; null leaves it to WebView2 (beside the program).
fn dataFolder() ?[*:0]const u16 {
    return if (data_set) &data_directory else null;
}

/// Puts this application's web data (storage, cookies, caches) in
/// `%LOCALAPPDATA%\<identifier>`, the counterpart of `~/.local/share/<identifier>`: every
/// Lepton page has the same origin, so a shared folder would share storage. Call before
/// `open`. False when `LOCALAPPDATA` is not set.
/// `shobjidl.h`; declared here rather than pulling that header into the translation.
extern "shell32" fn SetCurrentProcessExplicitAppUserModelID(id: [*:0]const u16) callconv(.winapi) c.HRESULT;

pub fn useApplicationDirectories(identifier: []const u8) bool {
    var name: [256]u16 = undefined;
    const units = std.unicode.utf8ToUtf16Le(name[0 .. name.len - 1], identifier[0..@min(identifier.len, 80)]) catch return false;
    name[units] = 0;
    // The same identifier as the installer's Start menu shortcut (`PKEY_AppUserModel_ID`,
    // `lepton package` MSI): the taskbar groups this process's windows under it. Before
    // any window, as Windows requires.
    _ = SetCurrentProcessExplicitAppUserModelID(name[0..units :0]);
    var base: [c.MAX_PATH]u16 = undefined;
    const got = c.GetEnvironmentVariableW(W("LOCALAPPDATA"), &base, base.len);
    if (got == 0 or got >= base.len) return false;
    if (got + 1 + units >= data_directory.len) return false;
    @memcpy(data_directory[0..got], base[0..got]);
    data_directory[got] = '\\';
    @memcpy(data_directory[got + 1 ..][0..units], name[0..units]);
    data_directory[got + 1 + units] = 0;
    _ = c.CreateDirectoryW(&data_directory, null);
    data_set = true;
    return true;
}

/// An explicit data folder (UTF-8 path), for a caller with its own opinion.
pub fn setDataDirectory(path: [*:0]const u8) void {
    const text = std.mem.span(path);
    const units = std.unicode.utf8ToUtf16Le(data_directory[0 .. data_directory.len - 1], text[0..@min(text.len, c.MAX_PATH / 3)]) catch return;
    data_directory[units] = 0;
    data_set = true;
}

pub const loadedBackend = start.loadedBackend;
pub const pump = start.pump;
pub const pumpBlocking = start.pumpBlocking;

/// Ends `pumpBlocking`'s wait at least every `interval_ms`: a thread timer posts
/// `WM_TIMER` to this thread's queue. Returns the timer id (0 = refused).
pub fn wakeEvery(interval_ms: u32) u32 {
    return @truncate(c.SetTimer(null, 0, interval_ms, null));
}

// --- the view ------------------------------------------------------------------------------

pub const View = struct {
    /// The requests a view hands to the bridge: everything on the core's host.
    pub const filter = W("http://lepton.localhost/*");

    window: c.HWND,
    environment: *c.ICoreWebView2Environment,
    controller: *c.ICoreWebView2Controller,
    webview: *c.ICoreWebView2,

    bridge: bridge_mod.Bridge = .{},
    /// Set when the user closed the window or the page called `window.close()`.
    closed: bool = false,

    title: [256]u8 = @splat(0),
    title_len: usize = 0,
    /// The page's element is fullscreen: the window is borderless over its monitor.
    fullscreen: bool = false,
    restore_placement: c.WINDOWPLACEMENT = undefined,
    /// The ring's size the transport was injected for; 0 before `injectTransport`.
    transport_len: usize = 0,
    last_state: u32 = 0,

    /// How often a process of the page's ended by itself lately (`recovery.zig`).
    recovery: recovery.Recovery = .{},
    /// The page being opened takes over from one that ended: it gets the keyboard too.
    refocus: bool = false,
    /// That page has loaded.
    arrived: bool = false,
    /// The address the application starts at, for a new engine that has no page to reload.
    home: [1024]u8 = undefined,
    home_len: usize = 0,
    /// What the taskbar button shows, kept for when Windows makes the button (again).
    taskbar_state: taskbar_state_mod.State = .{},
    taskbar_ready: bool = false,

    /// No title bar: the page draws its own (`setDecorations(false)`).
    frameless: bool = false,
    chrome: chrome_mod.Chrome = .{},

    owner: window.Owner = undefined,
    owned: bool = false,
    resources: c.ICoreWebView2WebResourceRequestedEventHandler = Resources.make(),
    titles: c.ICoreWebView2DocumentTitleChangedEventHandler = Titles.make(),
    close_requests: c.ICoreWebView2WindowCloseRequestedEventHandler = CloseRequests.make(),
    failures: c.ICoreWebView2ProcessFailedEventHandler = Failures.make(),
    new_windows: c.ICoreWebView2NewWindowRequestedEventHandler = NewWindows.make(),
    navigations: c.ICoreWebView2NavigationStartingEventHandler = Navigations.make(),
    arrivals: c.ICoreWebView2NavigationCompletedEventHandler = Arrivals.make(),
    fullscreens: c.ICoreWebView2ContainsFullScreenElementChangedEventHandler = Fullscreens.make(),
    script_added: ScriptAddedHandler = ScriptAdded.make(),
    permission_requests: c.ICoreWebView2PermissionRequestedEventHandler = permissions.Handler.make(),
    /// The page's `console` in the terminal, Debug builds only (`console.zig`).
    console_messages: c.ICoreWebView2DevToolsProtocolEventReceivedEventHandler = console.Received.make(),
    console_enabled: c.ICoreWebView2CallDevToolsProtocolMethodCompletedHandler = console.Enabled.make(),
    /// The page's notifications as Windows ones, from the application (`notifications.zig`).
    notifications_received: c.ICoreWebView2NotificationReceivedEventHandler = notifications.Handler.make(),
    downloads_starting: c.ICoreWebView2DownloadStartingEventHandler = downloads.Handler.make(),

    /// Finds the runtime, opens a hidden window and brings the engine up in it.
    pub fn open() Error!View {
        // A web view needs Windows 10 or 11: WebView2 stopped at 109 on 8.1 and older and gets
        // no security fixes there, so a page is not run in it even where it is installed.
        // Checked here, not in the PE header: a 10.0 subsystem version there left the
        // program running with no window and no WebView2 process on Windows Server 2025,
        // while the same bytes with 6.0 opened (measured, `windows` workflow).
        if (@intFromEnum(std.zig.system.windows.detectRuntimeVersion()) < @intFromEnum(std.Target.Os.WindowsVersion.win10)) {
            tell("This application needs Windows 10 or 11: it shows its pages with WebView2, which gets no security fixes on older Windows.");
            return error.OldWindows;
        }
        window.becomeDpiAware();
        const com = c.CoInitializeEx(null, c.COINIT_APARTMENTTHREADED);
        if (com != c.S_OK and com != c.S_FALSE) return error.Com;

        const hwnd = window.open(800, 600) orelse return error.NoWindow;
        errdefer _ = c.DestroyWindow(hwnd);

        const started = Engine.start(hwnd, dataFolder()) catch |failure| return if (failure == error.NoRuntime) noRuntime() else failure;
        configure(started.webview);
        return .{ .window = hwnd, .environment = started.environment, .controller = started.controller, .webview = started.webview };
    }

    /// Developer tools and the browser's own keys (F5, Ctrl+F, Ctrl+P) in Debug builds
    /// only — WPE binds no key, and a shipped application is not a browser. The right-click
    /// menu is Lepton's default one (`context_menu.zig`: editing items only) unless
    /// `window.contextMenu` is false. The status bar (a link's URL at the bottom) never.
    pub fn configure(core: *c.ICoreWebView2) void {
        var settings: [*c]c.ICoreWebView2Settings = null;
        if (!wv.ok(core.lpVtbl.*.get_Settings.?(core, &settings)) or settings == null) return;
        defer _ = settings.*.lpVtbl.*.Release.?(settings);
        const debug: c.BOOL = if (builtin.mode == std.builtin.OptimizeMode.Debug) c.TRUE else c.FALSE;
        _ = settings.*.lpVtbl.*.put_AreDevToolsEnabled.?(settings, debug);
        _ = settings.*.lpVtbl.*.put_AreDefaultContextMenusEnabled.?(settings, if (shared_menu.enabled) c.TRUE else c.FALSE);
        if (shared_menu.enabled) context_menu.watch(core);
        _ = settings.*.lpVtbl.*.put_IsStatusBarEnabled.?(settings, c.FALSE);
        var third: ?*c.ICoreWebView2Settings3 = null;
        if (wv.ok(settings.*.lpVtbl.*.QueryInterface.?(settings, &c.IID_ICoreWebView2Settings3, @ptrCast(&third)))) {
            if (third) |keys| {
                _ = keys.lpVtbl.*.put_AreBrowserAcceleratorKeysEnabled.?(keys, debug);
                _ = keys.lpVtbl.*.Release.?(keys);
            }
        }
    }

    /// Hands the window's events to this view. `self` is the address the window keeps.
    fn own(self: *View) void {
        if (self.owned) return;
        self.owned = true;
        self.owner = .{
            .context = self,
            .resized = &onResized,
            .state_changed = &onStateChanged,
            .close_requested = &onCloseRequested,
            .moved = &onMoved,
            .focused = &onFocused,
            .taskbar_ready = &onTaskbarReady,
        };
        window.attach(self.window, &self.owner);
        self.followTheme();
    }

    fn followTheme(self: *View) void {
        // The title bar takes the page's `theme-color` and `color-scheme` (`chrome.zig`).
        self.chrome.followTheme(self.window, self.webview, &self.bridge);
    }

    /// Sizes the window's client area to `width` × `height` logical pixels.
    pub fn resized(self: *View, width: i32, height: i32) void {
        window.setClientSize(self.window, @intCast(@max(width, 1)), @intCast(@max(height, 1)), self.frameless);
        self.fitController();
    }

    pub fn map(self: *View) void {
        self.own();
        window.show(self.window);
        self.showController();
    }

    fn showController(self: *View) void {
        _ = self.controller.lpVtbl.*.put_IsVisible.?(self.controller, c.TRUE);
        self.fitController();
        onFocused(self);
    }

    fn fitController(self: *View) void {
        var rect: c.RECT = undefined;
        if (c.GetClientRect(self.window, &rect) != 0) _ = self.controller.lpVtbl.*.put_Bounds.?(self.controller, rect);
    }

    /// Titles the window `title`, then follows the page's `document.title`, falling back
    /// to `title` whenever the page has none.
    pub fn setTitle(self: *View, title: []const u8) void {
        const kept = names.cut(title, self.title.len - 1);
        @memcpy(self.title[0..kept.len], kept);
        self.title_len = kept.len;
        self.own();
        self.followTitle();
        self.showTitle();
    }

    fn followTitle(self: *View) void {
        var token: c.EventRegistrationToken = undefined;
        _ = self.webview.lpVtbl.*.add_DocumentTitleChanged.?(self.webview, &self.titles, &token);
    }

    fn showTitle(self: *View) void {
        var wide: c.LPWSTR = null;
        var page_buffer: [768]u8 = undefined;
        const page = if (wv.ok(self.webview.lpVtbl.*.get_DocumentTitle.?(self.webview, &wide))) wv.takeString(wide, &page_buffer) else "";
        // A page without `<title>` reads back as its address (WebView2 fills one in);
        // that is not a name the window should carry.
        const own_title = page.len == 0 or std.mem.startsWith(u8, page, "http://") or std.mem.startsWith(u8, page, "https://") or
            std.mem.startsWith(u8, page, "about:") or std.mem.startsWith(u8, page, host);
        const shown = if (own_title) self.title[0..self.title_len] else page;
        window.setTitle(self.window, shown);
        self.bridge.showTitle(shown);
    }

    /// Answers `http://lepton.localhost/*` from the bridge, and wires the window's
    /// commands and events to it.
    pub fn startBridge(self: *View) void {
        self.own();
        self.bridge.recorder = @import("../record.zig").Recorder.fromEnvironment();
        self.bridge.page_replay = @import("../page_replay.zig").fromEnvironment();
        if (self.bridge.page_replay) |*script| script.closeWhenDone(&self.bridge.close_requested);
        self.bridge.window = .{ .context = self, .act = &windowAct, .state = &windowState, .permission = &permissions.answer, .start_drag = &windowDrag, .menu = &windowMenu, .taskbar = &windowTaskbar };
        self.last_state = self.stateBits();
        self.listen();
    }

    /// What this view hears from its engine; again for a new one (`rebuild`).
    fn listen(self: *View) void {
        _ = self.webview.lpVtbl.*.AddWebResourceRequestedFilter.?(self.webview, View.filter, c.COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL);
        var token: c.EventRegistrationToken = undefined;
        _ = self.webview.lpVtbl.*.add_WebResourceRequested.?(self.webview, &self.resources, &token);
        _ = self.webview.lpVtbl.*.add_NewWindowRequested.?(self.webview, &self.new_windows, &token);
        _ = self.webview.lpVtbl.*.add_NavigationStarting.?(self.webview, &self.navigations, &token);
        _ = self.webview.lpVtbl.*.add_ContainsFullScreenElementChanged.?(self.webview, &self.fullscreens, &token);
        if (recovery.enabled) {
            _ = self.webview.lpVtbl.*.add_ProcessFailed.?(self.webview, &self.failures, &token);
            _ = self.webview.lpVtbl.*.add_NavigationCompleted.?(self.webview, &self.arrivals, &token);
        }
        permissions.watch(self.webview, &self.bridge, &self.permission_requests);
        downloads.watch(self.webview, &self.bridge, &self.downloads_starting);
        console.watch(self.webview, &self.console_messages, &self.console_enabled);
        notifications.watch(self.webview, &self.notifications_received);
    }

    /// The window going away — the user, or the page's `window.close()` — ends the run.
    pub fn watchClose(self: *View) void {
        self.own();
        var token: c.EventRegistrationToken = undefined;
        _ = self.webview.lpVtbl.*.add_WindowCloseRequested.?(self.webview, &self.close_requests, &token);
    }

    /// `globalThis.__lepton` before every document's own scripts, sized for the ring.
    /// Returns once WebView2 has it: a page navigated to earlier can start without it
    /// ("not running inside a Lepton window", measured).
    pub fn injectTransport(self: *View, region_len: usize) bool {
        self.transport_len = region_len;
        start.startup.script = null;
        if (!self.addTransportTo(self.webview, &self.script_added)) return false;
        start.waitFor(start.scriptArrived) catch return false;
        return wv.ok(start.startup.script.?);
    }

    /// The same transport for another view of this application (`popup.zig`); `added` hears
    /// when it is in place.
    pub fn addTransportTo(self: *View, core: *c.ICoreWebView2, added: *ScriptAddedHandler) bool {
        if (self.transport_len == 0) return false;
        var source: [16384]u8 = undefined;
        const text = transport.script(&source, self.transport_len, &self.bridge.registry, self.bridge.pageOrigin(), self.bridge.application) catch return false;
        var wide: [16384:0]u16 = undefined;
        const units = std.unicode.utf8ToUtf16Le(wide[0 .. wide.len - 1], text) catch return false;
        wide[units] = 0;
        return wv.ok(core.lpVtbl.*.AddScriptToExecuteOnDocumentCreated.?(core, &wide, added));
    }

    pub fn load(self: *View, location: [:0]const u8) void {
        if (location.len <= self.home.len) {
            @memcpy(self.home[0..location.len], location);
            self.home_len = location.len;
        }
        self.navigate(location);
    }

    fn navigate(self: *View, location: []const u8) void {
        var wide: [4096:0]u16 = undefined;
        const units = std.unicode.utf8ToUtf16Le(wide[0 .. wide.len - 1], location) catch return;
        wide[units] = 0;
        _ = self.webview.lpVtbl.*.Navigate.?(self.webview, &wide);
    }

    pub fn close(self: *View) void {
        popup.closeAll();
        if (self.bridge.recorder) |*recorder| recorder.close();
        request.forgetTimeout(&reopen, self);
        request.forgetTimeout(&restart, self);
        request.forgetTimeout(&handKeyboard, self);
        self.engine().release();
        _ = c.DestroyWindow(self.window);
        self.* = undefined;
    }

    fn engine(self: *const View) Engine {
        return .{ .environment = self.environment, .controller = self.controller, .webview = self.webview };
    }

    // --- a process of the page's ended by itself (`recovery.zig`) ----------------------------

    /// The page's own process: WebView2 has a new one, and `Reload` is the page in it.
    fn reopen(data: ?*anyopaque) callconv(.c) c_int {
        const self: *View = @ptrCast(@alignCast(data orelse return 0));
        if (self.closed) return 0;
        self.setFullscreen(false);
        self.takeOver();
        switch (self.recovery.decide("the page's process")) {
            .reopen => _ = self.webview.lpVtbl.*.Reload.?(self.webview),
            .stop => {
                var address: [256]u8 = undefined;
                self.navigate(recovery.stoppedAddress(&address) catch return 0);
            },
        }
        return 0;
    }

    fn takeOver(self: *View) void {
        self.refocus = true;
        self.arrived = false;
    }

    /// Gives the page that took over the keyboard, once it is there and the window in front.
    fn handKeyboard(data: ?*anyopaque) callconv(.c) c_int {
        const self: *View = @ptrCast(@alignCast(data orelse return 0));
        if (self.closed or !self.refocus or !self.arrived) return 0;
        if (c.GetForegroundWindow() != self.window) return 0;
        self.refocus = false;
        // From the engine's own window to ours first, or `MoveFocus` finds nothing to move.
        _ = c.SetFocus(self.window);
        onFocused(self);
        return 0;
    }

    /// The browser process, and every view of this application with it: a new engine is
    /// started in the same window. Without one there is nothing to show even a message
    /// in, so that is said by the system and the application ends.
    fn restart(data: ?*anyopaque) callconv(.c) c_int {
        const self: *View = @ptrCast(@alignCast(data orelse return 0));
        if (self.closed) return 0;
        self.setFullscreen(false);
        popup.closeAll();
        self.takeOver();
        var buffer: [256]u8 = undefined;
        const address: []const u8 = switch (self.recovery.decide("the engine's process")) {
            .reopen => self.home[0..self.home_len],
            .stop => recovery.stoppedAddress(&buffer) catch return 0,
        };
        self.rebuild(address) catch {
            // The old engine's last processes may still hold the data folder.
            c.Sleep(1000);
            self.rebuild(address) catch {
                tell("The part of this application that shows its window stopped working and could not be started again. Start the application again.");
                onCloseRequested(self);
            };
        };
        return 0;
    }

    fn rebuild(self: *View, address: []const u8) Error!void {
        const fresh = try Engine.start(self.window, dataFolder());
        configure(fresh.webview);
        self.engine().release();
        self.environment = fresh.environment;
        self.controller = fresh.controller;
        self.webview = fresh.webview;
        self.followTheme();
        if (self.frameless) _ = chrome_mod.allowDragRegions(self.webview);
        self.followTitle();
        self.listen();
        self.watchClose();
        if (self.transport_len != 0 and !self.injectTransport(self.transport_len)) return error.Environment;
        self.showController();
        self.navigate(address);
    }

    // --- window commands and events ---------------------------------------------------------

    fn stateBits(self: *View) u32 {
        var bits = window.stateOf(self.window);
        if (self.fullscreen) bits |= invoke.WindowState.fullscreen;
        return bits;
    }

    fn windowAct(data: ?*anyopaque, action: invoke.WindowAction) bool {
        const self: *View = @ptrCast(@alignCast(data orelse return false));
        const show: c_int = switch (action) {
            .minimize => c.SW_MINIMIZE,
            .maximize => c.SW_MAXIMIZE,
            .unmaximize => c.SW_RESTORE,
        };
        _ = c.ShowWindow(self.window, show);
        return true;
    }

    fn windowDrag(data: ?*anyopaque) bool {
        const self: *View = @ptrCast(@alignCast(data orelse return false));
        return window.startDrag(self.window);
    }

    fn windowMenu(data: ?*anyopaque, menu: []const u8, later: invoke.Later) bool {
        const self: *View = @ptrCast(@alignCast(data orelse return false));
        return chrome_mod.showMenu(self.window, menu, later);
    }

    fn windowTaskbar(data: ?*anyopaque, state: taskbar_state_mod.State) bool {
        const self: *View = @ptrCast(@alignCast(data orelse return false));
        self.taskbar_state = state;
        // Before the button exists there is nothing to draw on: `onTaskbarReady` does it.
        return !self.taskbar_ready or self.drawTaskbar();
    }

    fn drawTaskbar(self: *View) bool {
        const state = self.taskbar_state;
        return taskbar.show(self.window, window.dpiOf(self.window), state.count, switch (state.progress) {
            taskbar_state_mod.no_progress => .none,
            taskbar_state_mod.busy => .busy,
            else => .{ .part = state.progress },
        });
    }

    fn onTaskbarReady(context: *anyopaque) void {
        const self: *View = @ptrCast(@alignCast(context));
        self.taskbar_ready = true;
        if (!self.taskbar_state.isEmpty()) _ = self.drawTaskbar();
    }

    /// With `false` the window has no title bar and the page draws its own: it keeps the
    /// resize borders, shadow and snap, and drags the window with `window.start_drag` or
    /// CSS `app-region: drag`. Call before `resized`, which sizes the client area for it.
    pub fn setDecorations(self: *View, decorated: bool) void {
        self.frameless = !decorated;
        self.own();
        window.setFrameless(self.window, self.frameless);
        if (self.frameless) _ = chrome_mod.allowDragRegions(self.webview);
    }

    fn windowState(data: ?*anyopaque) ?u32 {
        const self: *View = @ptrCast(@alignCast(data orelse return null));
        return self.stateBits();
    }

    fn onResized(context: *anyopaque, _: u32, _: u32) void {
        const self: *View = @ptrCast(@alignCast(context));
        self.fitController();
        const size = window.logicalClientSize(self.window);
        if (size[0] != 0 and size[1] != 0) {
            var bytes: [8]u8 = undefined;
            std.mem.writeInt(u32, bytes[0..4], size[0], .little);
            std.mem.writeInt(u32, bytes[4..8], size[1], .little);
            _ = self.bridge.emit(events.window_resized, &bytes) catch {};
        }
        onStateChanged(context);
    }

    fn onStateChanged(context: *anyopaque) void {
        const self: *View = @ptrCast(@alignCast(context));
        const bits = self.stateBits();
        if (bits == self.last_state) return;
        self.last_state = bits;
        var bytes: [4]u8 = undefined;
        std.mem.writeInt(u32, &bytes, bits, .little);
        _ = self.bridge.emit(events.window_state, &bytes) catch {};
    }

    fn onCloseRequested(context: *anyopaque) void {
        const self: *View = @ptrCast(@alignCast(context));
        self.closed = true;
        // Wakes `pumpBlocking`, which may be asleep until the next timer.
        _ = c.PostMessageW(self.window, c.WM_NULL, 0, 0);
    }

    fn onMoved(context: *anyopaque) void {
        const self: *View = @ptrCast(@alignCast(context));
        _ = self.controller.lpVtbl.*.NotifyParentWindowPositionChanged.?(self.controller);
    }

    fn onFocused(context: *anyopaque) void {
        const self: *View = @ptrCast(@alignCast(context));
        _ = self.controller.lpVtbl.*.MoveFocus.?(self.controller, c.COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC);
        // A page that took over while the window was behind others: in here, while Windows
        // is still bringing the window to the front, that moves the focus to the engine's
        // window but no key reaches the page (measured in CI). Once more after it.
        if (!self.refocus) return;
        request.forgetTimeout(&handKeyboard, self);
        request.timeoutOnce(50, &handKeyboard, self);
    }

    /// The page's element went fullscreen or back: the window follows, borderless over
    /// its monitor, and `window.state` says so.
    fn setFullscreen(self: *View, on: bool) void {
        if (on == self.fullscreen) return;
        self.fullscreen = on;
        if (on) {
            self.restore_placement.length = @sizeOf(c.WINDOWPLACEMENT);
            _ = c.GetWindowPlacement(self.window, &self.restore_placement);
            const monitor = c.MonitorFromWindow(self.window, c.MONITOR_DEFAULTTONEAREST);
            var info: c.MONITORINFO = undefined;
            info.cbSize = @sizeOf(c.MONITORINFO);
            if (c.GetMonitorInfoW(monitor, &info) == 0) return;
            const style = c.GetWindowLongW(self.window, c.GWL_STYLE);
            _ = c.SetWindowLongW(self.window, c.GWL_STYLE, style & ~@as(c_long, c.WS_OVERLAPPEDWINDOW));
            const r = info.rcMonitor;
            _ = c.SetWindowPos(self.window, c.HWND_TOP, r.left, r.top, r.right - r.left, r.bottom - r.top, c.SWP_FRAMECHANGED | c.SWP_NOOWNERZORDER);
        } else {
            const style = c.GetWindowLongW(self.window, c.GWL_STYLE);
            _ = c.SetWindowLongW(self.window, c.GWL_STYLE, style | @as(c_long, c.WS_OVERLAPPEDWINDOW));
            _ = c.SetWindowPlacement(self.window, &self.restore_placement);
            _ = c.SetWindowPos(self.window, null, 0, 0, 0, 0, c.SWP_NOMOVE | c.SWP_NOSIZE | c.SWP_NOZORDER | c.SWP_NOOWNERZORDER | c.SWP_FRAMECHANGED);
        }
        onStateChanged(self);
    }
};

// --- event handlers, each embedded in the view and finding it by field -------------------

fn viewOf(comptime field: []const u8, pointer: anytype) *View {
    const typed: *@FieldType(View, field) = @ptrCast(pointer);
    return @alignCast(@fieldParentPtr(field, typed));
}

fn onResource(
    this: [*c]c.ICoreWebView2WebResourceRequestedEventHandler,
    _: [*c]c.ICoreWebView2,
    args: [*c]c.ICoreWebView2WebResourceRequestedEventArgs,
) callconv(.winapi) c.HRESULT {
    const self = viewOf("resources", this);
    const pending = request.begin(self.environment, args) orelse return c.S_OK;
    self.bridge.deliver(pending);
    // The event's own reference: a request the bridge kept (`ref`) lives on.
    request.unref(pending);
    return c.S_OK;
}

/// Why the program cannot start, where a release build has no console to print it to.
fn tell(text: []const u8) void {
    var wide: [256:0]u16 = undefined;
    const len = std.unicode.utf8ToUtf16Le(&wide, text) catch return;
    wide[len] = 0;
    _ = c.MessageBoxW(null, &wide, null, c.MB_OK | c.MB_ICONERROR);
}

fn noRuntime() Error {
    tell("This application needs the WebView2 runtime, which comes with Windows 10 and 11. Install it from Microsoft (\"Microsoft Edge WebView2 Runtime\") and start the application again.");
    return error.NoRuntime;
}

fn onTitle(this: [*c]c.ICoreWebView2DocumentTitleChangedEventHandler, _: [*c]c.ICoreWebView2, _: [*c]c.IUnknown) callconv(.winapi) c.HRESULT {
    viewOf("titles", this).showTitle();
    return c.S_OK;
}

/// The page that took over from one that ended is there. A window already in front is told
/// nothing by Windows (no `WM_SETFOCUS`), so the keyboard is handed on here; one behind
/// others takes it when it comes to the front, not before.
fn onArrival(this: [*c]c.ICoreWebView2NavigationCompletedEventHandler, _: [*c]c.ICoreWebView2, _: [*c]c.ICoreWebView2NavigationCompletedEventArgs) callconv(.winapi) c.HRESULT {
    const self = viewOf("arrivals", this);
    self.arrived = true;
    _ = View.handKeyboard(self);
    return c.S_OK;
}

/// A process of the engine's ended. The page's and the browser's leave the window empty;
/// the others (GPU, network, an embedded frame's) WebView2 starts again itself, and one
/// that only does not answer may yet. Acted on from the message loop, not in here: a new
/// engine is waited for, which a handler may not do.
fn onProcessFailed(this: [*c]c.ICoreWebView2ProcessFailedEventHandler, _: [*c]c.ICoreWebView2, args: [*c]c.ICoreWebView2ProcessFailedEventArgs) callconv(.winapi) c.HRESULT {
    const self = viewOf("failures", this);
    switch (failedKind(args)) {
        c.COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED => request.timeoutOnce(50, &View.restart, self),
        c.COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED => request.timeoutOnce(50, &View.reopen, self),
        else => {},
    }
    return c.S_OK;
}

pub fn failedKind(args: [*c]c.ICoreWebView2ProcessFailedEventArgs) c.COREWEBVIEW2_PROCESS_FAILED_KIND {
    var kind: c.COREWEBVIEW2_PROCESS_FAILED_KIND = c.COREWEBVIEW2_PROCESS_FAILED_KIND_UTILITY_PROCESS_EXITED;
    _ = args.*.lpVtbl.*.get_ProcessFailedKind.?(args, &kind);
    return kind;
}

fn onCloseRequest(this: [*c]c.ICoreWebView2WindowCloseRequestedEventHandler, _: [*c]c.ICoreWebView2, _: [*c]c.IUnknown) callconv(.winapi) c.HRESULT {
    View.onCloseRequested(viewOf("close_requests", this));
    return c.S_OK;
}

/// Links that leave the application open in the user's browser, as on Linux
/// (`features.isExternal`); anything else stays in this window.
fn openExternally(uri: []const u8) void {
    // `ShellExecuteW` runs whatever handler a scheme has: only the web and mail.
    if (!features.mayOpenOutside(uri)) return;
    var wide: [4096:0]u16 = undefined;
    const units = std.unicode.utf8ToUtf16Le(wide[0 .. wide.len - 1], uri[0..@min(uri.len, 4000)]) catch return;
    wide[units] = 0;
    _ = c.ShellExecuteW(null, W("open"), &wide, null, null, c.SW_SHOWNORMAL);
}

fn onNewWindow(this: [*c]c.ICoreWebView2NewWindowRequestedEventHandler, _: [*c]c.ICoreWebView2, args: [*c]c.ICoreWebView2NewWindowRequestedEventArgs) callconv(.winapi) c.HRESULT {
    var wide: c.LPWSTR = null;
    var buffer: [4096 * 3]u8 = undefined;
    const uri = if (wv.ok(args.*.lpVtbl.*.get_Uri.?(args, &wide))) wv.takeString(wide, &buffer) else "";
    // Never WebView2's own browser window: it would have no channel to the core. The
    // application's pages open in a window of its own (`popup.zig`), the web in the
    // user's browser.
    _ = args.*.lpVtbl.*.put_Handled.?(args, c.TRUE);
    if (!features.isOwnPage(uri)) {
        openExternally(uri);
    } else {
        _ = popup.open(viewOf("new_windows", this), args);
    }
    return c.S_OK;
}

fn onNavigation(_: [*c]c.ICoreWebView2NavigationStartingEventHandler, _: [*c]c.ICoreWebView2, args: [*c]c.ICoreWebView2NavigationStartingEventArgs) callconv(.winapi) c.HRESULT {
    var wide: c.LPWSTR = null;
    var buffer: [4096 * 3]u8 = undefined;
    const uri = if (wv.ok(args.*.lpVtbl.*.get_Uri.?(args, &wide))) wv.takeString(wide, &buffer) else "";
    // Any way the window's document leaves the application — a link, a script setting
    // `location`, a form — ends here: `NavigationStarting` is the top document's.
    if (!features.isOwnPage(uri)) {
        _ = args.*.lpVtbl.*.put_Cancel.?(args, c.TRUE);
        openExternally(uri);
    }
    return c.S_OK;
}

fn onFullscreen(this: [*c]c.ICoreWebView2ContainsFullScreenElementChangedEventHandler, sender: [*c]c.ICoreWebView2, _: [*c]c.IUnknown) callconv(.winapi) c.HRESULT {
    var contains: c.BOOL = c.FALSE;
    _ = sender.*.lpVtbl.*.get_ContainsFullScreenElement.?(sender, &contains);
    viewOf("fullscreens", this).setFullscreen(contains != c.FALSE);
    return c.S_OK;
}

fn onScriptAdded(_: [*c]ScriptAddedHandler, hr: c.HRESULT, _: c.LPCWSTR) callconv(.winapi) c.HRESULT {
    start.startup.script = hr;
    return c.S_OK;
}

const Resources = wv.Handler(c.ICoreWebView2WebResourceRequestedEventHandler, c.ICoreWebView2WebResourceRequestedEventHandlerVtbl, &c.IID_ICoreWebView2WebResourceRequestedEventHandler, onResource);
const Arrivals = wv.Handler(c.ICoreWebView2NavigationCompletedEventHandler, c.ICoreWebView2NavigationCompletedEventHandlerVtbl, &c.IID_ICoreWebView2NavigationCompletedEventHandler, onArrival);
const Titles = wv.Handler(c.ICoreWebView2DocumentTitleChangedEventHandler, c.ICoreWebView2DocumentTitleChangedEventHandlerVtbl, &c.IID_ICoreWebView2DocumentTitleChangedEventHandler, onTitle);
const CloseRequests = wv.Handler(c.ICoreWebView2WindowCloseRequestedEventHandler, c.ICoreWebView2WindowCloseRequestedEventHandlerVtbl, &c.IID_ICoreWebView2WindowCloseRequestedEventHandler, onCloseRequest);
const Failures = wv.Handler(c.ICoreWebView2ProcessFailedEventHandler, c.ICoreWebView2ProcessFailedEventHandlerVtbl, &c.IID_ICoreWebView2ProcessFailedEventHandler, onProcessFailed);
const NewWindows = wv.Handler(c.ICoreWebView2NewWindowRequestedEventHandler, c.ICoreWebView2NewWindowRequestedEventHandlerVtbl, &c.IID_ICoreWebView2NewWindowRequestedEventHandler, onNewWindow);
const Navigations = wv.Handler(c.ICoreWebView2NavigationStartingEventHandler, c.ICoreWebView2NavigationStartingEventHandlerVtbl, &c.IID_ICoreWebView2NavigationStartingEventHandler, onNavigation);
const Fullscreens = wv.Handler(c.ICoreWebView2ContainsFullScreenElementChangedEventHandler, c.ICoreWebView2ContainsFullScreenElementChangedEventHandlerVtbl, &c.IID_ICoreWebView2ContainsFullScreenElementChangedEventHandler, onFullscreen);
const ScriptAddedHandler = c.ICoreWebView2AddScriptToExecuteOnDocumentCreatedCompletedHandler;
const ScriptAdded = wv.Handler(ScriptAddedHandler, c.ICoreWebView2AddScriptToExecuteOnDocumentCreatedCompletedHandlerVtbl, &c.IID_ICoreWebView2AddScriptToExecuteOnDocumentCreatedCompletedHandler, onScriptAdded);

/// Whether this build contains the WebView2 path.
pub fn is_available() bool {
    return @import("build_options").have_webview2;
}
