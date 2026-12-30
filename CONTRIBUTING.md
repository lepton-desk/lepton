# Contributing to Lepton

Lepton is a Zig core (window, rendering, IPC over shared memory) and a Rust CLI. You need
Rust (stable), Zig 0.16 or 0.17 and Node 20 or newer; `lepton info` checks the rest.

## Build from source

```bash
cargo build --release --bin lepton
./target/release/lepton new my-app --template vue-ts --target webview --plugins os,fs --install
```

On Arch, `packaging/aur/lepton-desk` builds the CLI as a package (`makepkg -si`). Its command
is `lepton-desk`, because `/usr/bin/lepton` belongs to Dropbox's JPEG compressor there.

## Checks

```bash
cargo test && cargo clippy --workspace --all-targets
(cd zig && zig build test && zig build test -Drender=native)   # Linux
```

On Windows, `zig build test` runs `zig/src/windows_tests.zig` (the core's root reaches the
Linux display layers) and `zig build win32-window-check` measures the native window from
the screen; PowerShell 5.1 has no `&&`, so run the commands one by one.

## Where things are

| path | |
|---|---|
| `zig/` | the core: IPC (`ipc/`), windows (`window/linux/`), rendering (`render/`), the engines (`render/webview/`: WPE, `webview2/`, `servo/`), the system layer (`platform/linux`, `platform/windows`) |
| `crates/cli` | the `lepton` command; `platform.rs` is the one place Linux and Windows differ |
| `crates/template_injector` | the templates and what Lepton adds to them |
| `crates/orchestrator` | toolchain discovery, process supervision |
| `crates/core_vendoring` | embeds the core into the CLI, so a new project builds offline |
| `packages/api` | `@lepton-desk/api` |
| `packages/cli`, `packages/cli-*` | `@lepton-desk/cli` (`npx lepton`) and its prebuilt binaries (`linux-x64`, `win32-x64`) |
| `packages/create-lepton-app` | `npm create lepton-app` |
| `packages/plugin-*` | plugins: `plugin-os`, `plugin-clipboard`, `plugin-fs`, `plugin-dialog` (TypeScript + Zig in one npm package, Linux and Windows halves) |
| `packages/servo-linux-x64` | the experimental Servo engine's library (built in CI) |
| `packages/setup-windows-x64` | the program inside `setup.exe` (`zig/src/setup/`) |
| `packages/appimage-runtime-linux-x64` | the AppImage runtime, unchanged |
| `servo/` | Lepton's Servo bridge and the patches it carries |
| `.github/workflows` | `zig` (core and plugins on Zig 0.16 and 0.17), `servo-bridge`, `wpe` (a template app opened and driven on WPE WebKit under a headless Wayland compositor), `windows` (a template app built, measured, packaged and installed on Windows Server 2025) |

What was measured, and where, is in [`docs/durum.md`](docs/durum.md) (Turkish).
