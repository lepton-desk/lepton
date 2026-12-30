//! What Wails' names are in Lepton, for `lepton migrate wails`. From Wails' own sources at
//! v2.17.8 (`runtime.d.ts`) and v3.2.0 (`@wailsio/runtime`), 2026-12-30.

use super::migrate::Effort;

/// Wails 2: the functions of `wailsjs/runtime`.
pub const SECOND: &[(&str, Effort, &str)] = &[
    (
        "EventsOn",
        Effort::Changes,
        "listen in @lepton-desk/api/event: the payload is bytes, not JSON",
    ),
    (
        "EventsOnMultiple",
        Effort::Changes,
        "listen in @lepton-desk/api/event, stopped by its own handler",
    ),
    (
        "EventsOnce",
        Effort::Changes,
        "listen in @lepton-desk/api/event, stopped by its own handler",
    ),
    (
        "EventsOff",
        Effort::Changes,
        "the function listen gives stops it",
    ),
    (
        "EventsOffAll",
        Effort::Changes,
        "the function listen gives stops it",
    ),
    (
        "EventsEmit",
        Effort::ByHand,
        "a command of yours: the page calls the core, it sends it no events",
    ),
    ("LogPrint", Effort::Changes, "console"),
    ("LogTrace", Effort::Changes, "console"),
    ("LogDebug", Effort::Changes, "console"),
    ("LogError", Effort::Changes, "console"),
    ("LogFatal", Effort::Changes, "console"),
    ("LogInfo", Effort::Changes, "console"),
    ("LogWarning", Effort::Changes, "console"),
    ("WindowReload", Effort::Changes, "location.reload()"),
    ("WindowReloadApp", Effort::Changes, "location.reload()"),
    (
        "WindowSetAlwaysOnTop",
        Effort::Missing,
        "no window above the others yet",
    ),
    (
        "WindowSetSystemDefaultTheme",
        Effort::Missing,
        "the window follows the system; the page's colours are CSS",
    ),
    (
        "WindowSetLightTheme",
        Effort::Missing,
        "the window follows the system; the page's colours are CSS",
    ),
    (
        "WindowSetDarkTheme",
        Effort::Missing,
        "the window follows the system; the page's colours are CSS",
    ),
    ("WindowCenter", Effort::Missing, "no window position yet"),
    ("WindowSetTitle", Effort::Changes, "document.title"),
    (
        "WindowFullscreen",
        Effort::Changes,
        "the page's requestFullscreen()",
    ),
    (
        "WindowUnfullscreen",
        Effort::Changes,
        "document.exitFullscreen()",
    ),
    (
        "WindowIsFullscreen",
        Effort::Changes,
        "state in @lepton-desk/api/window",
    ),
    (
        "WindowSetSize",
        Effort::Missing,
        "the page cannot size its window yet; window in lepton.config.json gives the first size",
    ),
    (
        "WindowGetSize",
        Effort::Changes,
        "innerWidth and innerHeight; onResized in @lepton-desk/api/window",
    ),
    (
        "WindowSetMaxSize",
        Effort::Missing,
        "no smallest or largest size yet",
    ),
    (
        "WindowSetMinSize",
        Effort::Missing,
        "no smallest or largest size yet",
    ),
    (
        "WindowSetPosition",
        Effort::Missing,
        "no window position yet",
    ),
    (
        "WindowGetPosition",
        Effort::Missing,
        "no window position yet",
    ),
    ("WindowHide", Effort::Missing, "no hiding yet"),
    (
        "WindowShow",
        Effort::Missing,
        "the window is always shown: no hiding yet",
    ),
    (
        "WindowMaximise",
        Effort::Changes,
        "maximize in @lepton-desk/api/window",
    ),
    (
        "WindowToggleMaximise",
        Effort::Changes,
        "toggleMaximize in @lepton-desk/api/window",
    ),
    (
        "WindowUnmaximise",
        Effort::Changes,
        "unmaximize in @lepton-desk/api/window",
    ),
    (
        "WindowIsMaximised",
        Effort::Changes,
        "state in @lepton-desk/api/window",
    ),
    (
        "WindowMinimise",
        Effort::Changes,
        "minimize in @lepton-desk/api/window",
    ),
    (
        "WindowUnminimise",
        Effort::Missing,
        "only the user brings it back",
    ),
    (
        "WindowIsMinimised",
        Effort::Missing,
        "state does not tell it",
    ),
    (
        "WindowIsNormal",
        Effort::Changes,
        "state in @lepton-desk/api/window",
    ),
    (
        "WindowSetBackgroundColour",
        Effort::Changes,
        "the page's CSS background",
    ),
    (
        "ScreenGetAll",
        Effort::Missing,
        "the window's own screen only: window.screen",
    ),
    (
        "BrowserOpenURL",
        Effort::Changes,
        "a link: one leaving the page opens in the user's browser",
    ),
    (
        "Environment",
        Effort::Changes,
        "platform and arch in @lepton-desk/plugin-os: promises",
    ),
    ("Quit", Effort::Changes, "close in @lepton-desk/api/window"),
    ("Hide", Effort::Missing, "no hiding yet"),
    (
        "Show",
        Effort::Missing,
        "the window is always shown: no hiding yet",
    ),
    (
        "ClipboardGetText",
        Effort::Changes,
        "readText in @lepton-desk/plugin-clipboard, after a click or a key",
    ),
    (
        "ClipboardSetText",
        Effort::Changes,
        "writeText in @lepton-desk/plugin-clipboard",
    ),
    (
        "OnFileDrop",
        Effort::Changes,
        "the page's drop event: the files' contents, not their paths",
    ),
    ("OnFileDropOff", Effort::Changes, "removeEventListener"),
    (
        "CanResolveFilePaths",
        Effort::Missing,
        "a dropped file's path is not told",
    ),
    (
        "ResolveFilePaths",
        Effort::Missing,
        "a dropped file's path is not told",
    ),
    ("InitializeNotifications", Effort::Changes, "not needed"),
    ("CleanupNotifications", Effort::Changes, "not needed"),
    (
        "IsNotificationAvailable",
        Effort::Changes,
        "the web's Notification; allow it in webPermissions",
    ),
    (
        "RequestNotificationAuthorization",
        Effort::Changes,
        "Notification.requestPermission()",
    ),
    (
        "CheckNotificationAuthorization",
        Effort::Changes,
        "Notification.permission",
    ),
    (
        "SendNotification",
        Effort::Changes,
        "the web's Notification; allow it in webPermissions",
    ),
    (
        "SendNotificationWithActions",
        Effort::Missing,
        "no buttons on notifications yet",
    ),
    (
        "RegisterNotificationCategory",
        Effort::Missing,
        "no buttons on notifications yet",
    ),
    (
        "RemoveNotificationCategory",
        Effort::Missing,
        "no buttons on notifications yet",
    ),
    (
        "RemoveNotification",
        Effort::Changes,
        "close() of the Notification",
    ),
    (
        "RemoveAllPendingNotifications",
        Effort::Changes,
        "close() of each Notification",
    ),
    (
        "RemovePendingNotification",
        Effort::Changes,
        "close() of each Notification",
    ),
    (
        "RemoveAllDeliveredNotifications",
        Effort::Changes,
        "close() of each Notification",
    ),
    (
        "RemoveDeliveredNotification",
        Effort::Changes,
        "close() of each Notification",
    ),
];

/// Wails 3: members of the objects of `@wailsio/runtime`. `Screens.` is every member not
/// named before it.
pub const THIRD: &[(&str, Effort, &str)] = &[
    (
        "Application.Quit",
        Effort::Changes,
        "close in @lepton-desk/api/window",
    ),
    ("Application.", Effort::Missing, "no hiding yet"),
    (
        "Browser.OpenURL",
        Effort::Changes,
        "a link: one leaving the page opens in the user's browser",
    ),
    (
        "Call.",
        Effort::Changes,
        "invoke in @lepton-desk/api/core: arguments and replies are bytes, not JSON",
    ),
    (
        "Clipboard.Text",
        Effort::Changes,
        "readText in @lepton-desk/plugin-clipboard, after a click or a key",
    ),
    (
        "Clipboard.SetText",
        Effort::Changes,
        "writeText in @lepton-desk/plugin-clipboard",
    ),
    (
        "Dialogs.OpenFile",
        Effort::Changes,
        "open in @lepton-desk/plugin-dialog: options of another shape",
    ),
    (
        "Dialogs.SaveFile",
        Effort::Changes,
        "save in @lepton-desk/plugin-dialog: options of another shape",
    ),
    (
        "Dialogs.",
        Effort::Changes,
        "a <dialog> of the page, or alert()",
    ),
    (
        "Events.On",
        Effort::Changes,
        "listen in @lepton-desk/api/event: the payload is bytes, not JSON",
    ),
    (
        "Events.OnMultiple",
        Effort::Changes,
        "listen in @lepton-desk/api/event, stopped by its own handler",
    ),
    (
        "Events.Once",
        Effort::Changes,
        "listen in @lepton-desk/api/event, stopped by its own handler",
    ),
    (
        "Events.Off",
        Effort::Changes,
        "the function listen gives stops it",
    ),
    (
        "Events.OffAll",
        Effort::Changes,
        "the function listen gives stops it",
    ),
    (
        "Events.Emit",
        Effort::ByHand,
        "a command of yours: the page calls the core, it sends it no events",
    ),
    (
        "Events.Types",
        Effort::Changes,
        "onStateChanged and onResized in @lepton-desk/api/window; the others have none",
    ),
    (
        "Flags.",
        Effort::ByHand,
        "a command of yours that answers them",
    ),
    (
        "Screens.",
        Effort::Missing,
        "the window's own screen only: window.screen",
    ),
    (
        "System.IsDarkMode",
        Effort::Changes,
        "matchMedia(\"(prefers-color-scheme: dark)\")",
    ),
    (
        "System.Environment",
        Effort::Changes,
        "platform and arch in @lepton-desk/plugin-os: promises",
    ),
    (
        "System.IsDebug",
        Effort::Changes,
        "import.meta.env.DEV, with Vite",
    ),
    (
        "System.IsAMD64",
        Effort::Changes,
        "arch in @lepton-desk/plugin-os: a promise",
    ),
    (
        "System.IsARM",
        Effort::Changes,
        "arch in @lepton-desk/plugin-os: a promise",
    ),
    (
        "System.IsARM64",
        Effort::Changes,
        "arch in @lepton-desk/plugin-os: a promise",
    ),
    (
        "System.IsWindows",
        Effort::Changes,
        "platform in @lepton-desk/plugin-os: a promise",
    ),
    (
        "System.IsLinux",
        Effort::Changes,
        "platform in @lepton-desk/plugin-os: a promise",
    ),
    (
        "System.IsMac",
        Effort::Changes,
        "platform in @lepton-desk/plugin-os: a promise",
    ),
    ("System.IsDesktop", Effort::Changes, "always so in Lepton"),
    ("System.IsMobile", Effort::Changes, "never so in Lepton"),
    ("System.IsIOS", Effort::Changes, "never so in Lepton"),
    ("System.IsAndroid", Effort::Changes, "never so in Lepton"),
    ("IOS.", Effort::Missing, "no phones"),
    ("Android.", Effort::Missing, "no phones"),
    ("Updater.", Effort::Missing, "no updater yet"),
    (
        "WML.",
        Effort::Missing,
        "no wml- attributes: a listener on the element",
    ),
    (
        "Stream",
        Effort::Missing,
        "no streams: events, or a command's reply",
    ),
    (
        "JSONStream",
        Effort::Missing,
        "no streams: events, or a command's reply",
    ),
    (
        "WailsSocket",
        Effort::Missing,
        "no streams: events, or a command's reply",
    ),
    (
        "CancellablePromise",
        Effort::Missing,
        "a call is not cancelled",
    ),
    (
        "Window.Close",
        Effort::Changes,
        "close in @lepton-desk/api/window",
    ),
    (
        "Window.Maximise",
        Effort::Changes,
        "maximize in @lepton-desk/api/window",
    ),
    (
        "Window.ToggleMaximise",
        Effort::Changes,
        "toggleMaximize in @lepton-desk/api/window",
    ),
    (
        "Window.UnMaximise",
        Effort::Changes,
        "unmaximize in @lepton-desk/api/window",
    ),
    (
        "Window.Restore",
        Effort::Changes,
        "unmaximize in @lepton-desk/api/window",
    ),
    (
        "Window.IsMaximised",
        Effort::Changes,
        "state in @lepton-desk/api/window",
    ),
    (
        "Window.Minimise",
        Effort::Changes,
        "minimize in @lepton-desk/api/window",
    ),
    (
        "Window.UnMinimise",
        Effort::Missing,
        "only the user brings it back",
    ),
    (
        "Window.IsMinimised",
        Effort::Missing,
        "state does not tell it",
    ),
    ("Window.IsFocused", Effort::Changes, "document.hasFocus()"),
    (
        "Window.Fullscreen",
        Effort::Changes,
        "the page's requestFullscreen()",
    ),
    (
        "Window.ToggleFullscreen",
        Effort::Changes,
        "the page's requestFullscreen()",
    ),
    (
        "Window.UnFullscreen",
        Effort::Changes,
        "document.exitFullscreen()",
    ),
    (
        "Window.IsFullscreen",
        Effort::Changes,
        "state in @lepton-desk/api/window",
    ),
    ("Window.SetTitle", Effort::Changes, "document.title"),
    ("Window.Reload", Effort::Changes, "location.reload()"),
    ("Window.ForceReload", Effort::Changes, "location.reload()"),
    (
        "Window.Size",
        Effort::Changes,
        "innerWidth and innerHeight; onResized in @lepton-desk/api/window",
    ),
    ("Window.Width", Effort::Changes, "innerWidth"),
    ("Window.Height", Effort::Changes, "innerHeight"),
    (
        "Window.SetBackgroundColour",
        Effort::Changes,
        "the page's CSS background",
    ),
    (
        "Window.OpenDevTools",
        Effort::Changes,
        "F12 in a debug build",
    ),
    (
        "Window.SetFrameless",
        Effort::Changes,
        "window.decorations in lepton.config.json, for the whole run",
    ),
    (
        "Window.SetSize",
        Effort::Missing,
        "the page cannot size its window yet; window in lepton.config.json gives the first size",
    ),
    (
        "Window.SetMinSize",
        Effort::Missing,
        "no smallest or largest size yet",
    ),
    (
        "Window.SetMaxSize",
        Effort::Missing,
        "no smallest or largest size yet",
    ),
    ("Window.Get", Effort::Missing, "Lepton opens one window"),
    (
        "Window.Show",
        Effort::Missing,
        "the window is always shown: no hiding yet",
    ),
    ("Window.Hide", Effort::Missing, "no hiding yet"),
    (
        "Window.SetAlwaysOnTop",
        Effort::Missing,
        "no window above the others yet",
    ),
    ("Window.Center", Effort::Missing, "no window position yet"),
    ("Window.Position", Effort::Missing, "no window position yet"),
    (
        "Window.SetPosition",
        Effort::Missing,
        "no window position yet",
    ),
    (
        "Window.RelativePosition",
        Effort::Missing,
        "no window position yet",
    ),
    (
        "Window.SetRelativePosition",
        Effort::Missing,
        "no window position yet",
    ),
    (
        "Window.Zoom",
        Effort::Missing,
        "no zoom of the window yet; CSS zoom scales the page",
    ),
    (
        "Window.ZoomIn",
        Effort::Missing,
        "no zoom of the window yet; CSS zoom scales the page",
    ),
    (
        "Window.ZoomOut",
        Effort::Missing,
        "no zoom of the window yet; CSS zoom scales the page",
    ),
    (
        "Window.ZoomReset",
        Effort::Missing,
        "no zoom of the window yet; CSS zoom scales the page",
    ),
    (
        "Window.GetZoom",
        Effort::Missing,
        "no zoom of the window yet; CSS zoom scales the page",
    ),
    (
        "Window.SetZoom",
        Effort::Missing,
        "no zoom of the window yet; CSS zoom scales the page",
    ),
    (
        "System.Capabilities",
        Effort::Missing,
        "no list of what the system can do",
    ),
    (
        "System.invoke",
        Effort::Missing,
        "a raw message to Go; invoke in @lepton-desk/api/core calls a command",
    ),
    (
        "Window.Focus",
        Effort::Missing,
        "the page cannot bring its window forward yet",
    ),
    (
        "Window.GetScreen",
        Effort::Missing,
        "the window's own screen only: window.screen",
    ),
    (
        "Window.SetScreen",
        Effort::Missing,
        "no window position yet",
    ),
    (
        "Window.DisableSizeConstraints",
        Effort::Missing,
        "no smallest or largest size yet",
    ),
    (
        "Window.EnableSizeConstraints",
        Effort::Missing,
        "no smallest or largest size yet",
    ),
    (
        "Window.Resizable",
        Effort::Missing,
        "the window can always be resized",
    ),
    (
        "Window.SetResizable",
        Effort::Missing,
        "the window can always be resized",
    ),
    (
        "Window.SetFullscreenButtonEnabled",
        Effort::Missing,
        "the title bar's buttons are not chosen",
    ),
    ("Window.Name", Effort::Missing, "Lepton opens one window"),
    (
        "Window.Print",
        Effort::Missing,
        "no counterpart; the page's print() was not tried",
    ),
    ("Window.SnapAssist", Effort::Missing, "no counterpart"),
    (
        "Window.HandlePlatformFileDrop",
        Effort::Missing,
        "a dropped file's path is not told",
    ),
    (
        "Window.ToggleFrameless",
        Effort::Changes,
        "window.decorations in lepton.config.json, for the whole run",
    ),
];

/// Wails 3's own services, by the package under `pkg/services`.
pub const SERVICES: &[(&str, Effort, &str)] = &[
    (
        "notifications",
        Effort::Changes,
        "the web's Notification; allow it in webPermissions",
    ),
    (
        "kvstore",
        Effort::Changes,
        "a JSON file with @lepton-desk/plugin-fs",
    ),
    (
        "sqlite",
        Effort::ByHand,
        "a database opened from the Zig core",
    ),
    (
        "log",
        Effort::Changes,
        "console in the page, std.log in Zig",
    ),
    (
        "fileserver",
        Effort::Missing,
        "files are read with @lepton-desk/plugin-fs",
    ),
    (
        "dock",
        Effort::Missing,
        "no macOS, and no badge on the taskbar",
    ),
];

/// What only the Go code shows: a name, what to look for, and what it is in Lepton.
pub const BACKEND: &[(&str, &[&str], Effort, &str)] = &[
    (
        "tray icon",
        &[".SystemTray.New", "NewSystemTray(", "systray."],
        Effort::Missing,
        "no tray icon yet",
    ),
    (
        "menu bar",
        &[
            "menu.NewMenu(",
            "menu.NewMenuFromItems(",
            ".Menu.Set(",
            ".Menu.SetApplicationMenu(",
            ".SetMenu(",
        ],
        Effort::Missing,
        "no menu bar; popupMenu in @lepton-desk/api/window is for context menus",
    ),
    (
        "context menus from Go",
        &[".ContextMenu.New(", ".ContextMenu.Add("],
        Effort::Changes,
        "popupMenu in @lepton-desk/api/window",
    ),
    (
        "global shortcuts",
        &[".GlobalShortcut."],
        Effort::Missing,
        "no global shortcuts yet",
    ),
    (
        "starting with the system",
        &[".Autostart."],
        Effort::Missing,
        "not yet",
    ),
    (
        "updater",
        &[".Updater.Init(", ".Updater.CheckAndInstall("],
        Effort::Missing,
        "no updater yet",
    ),
    (
        "one running copy",
        &["SingleInstanceLock:", "SingleInstance:"],
        Effort::Changes,
        "built in; onOpened in @lepton-desk/api/app",
    ),
    (
        "hidden instead of closed",
        &["HideWindowOnClose:"],
        Effort::Missing,
        "no hiding yet",
    ),
    (
        "file dialogs from Go",
        &[
            "runtime.OpenFileDialog(",
            "runtime.OpenMultipleFilesDialog(",
            "runtime.OpenDirectoryDialog(",
            "runtime.SaveFileDialog(",
            ".Dialog.OpenFile(",
            ".Dialog.SaveFile(",
        ],
        Effort::Changes,
        "open and save in @lepton-desk/plugin-dialog, called by the page",
    ),
    (
        "message boxes from Go",
        &[
            "runtime.MessageDialog(",
            ".Dialog.Info(",
            ".Dialog.Question(",
            ".Dialog.Warning(",
            ".Dialog.Error(",
        ],
        Effort::Changes,
        "a <dialog> of the page, or alert()",
    ),
    (
        "events from Go",
        &["runtime.EventsEmit(", ".Event.Emit(", ".Events.Emit("],
        Effort::ByHand,
        "events.emit, named in core.events.Declared",
    ),
    (
        "events to Go",
        &["runtime.EventsOn(", ".Event.On("],
        Effort::ByHand,
        "a command: the page sends the core no events",
    ),
];
