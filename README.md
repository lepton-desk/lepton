# Lepton

Build desktop applications for Linux and Windows with a web page for the interface and
**Zig** for the rest. The page runs in the web engine the system already has, so no browser
ships with your app. An app that needs no page can draw its window itself, with no web
engine at all.

[Website](https://lepton-desk.vercel.app/) ·
[Getting started](https://lepton-desk.vercel.app/docs/getting-started/) ·
[Documentation](https://lepton-desk.vercel.app/docs/configuration/) ·
[Releases](https://github.com/lepton-desk/lepton/releases) ·
[Türkçe](README.tr.md)

> **Status: beta.** The stable version is **0.1.8**, for Linux. **0.1.9-beta.2** adds
> Windows. **0.1.9-beta.3**, the last beta before 0.1.9, is not on npm yet; what comes with
> it is marked *beta.3* below.

## Start

You need Node 20 or newer and [Zig](https://ziglang.org/download/) 0.16 (0.17 works too from
0.1.9-beta.2). Linux also needs WPE WebKit 2.54 or newer; Windows 10 and 11 come with
WebView2.

```bash
npm create lepton-app@latest     # 0.1.8, Linux
npm create lepton-app@beta       # 0.1.9-beta.2, Linux and Windows
```

Then, in the new project:

```bash
npm run lepton dev               # opens the window; edits to the page show at once
npm run lepton build             # a release build
npm run lepton package           # the files you give to users
```

`pnpm`, `yarn` and `bun` work the same way. With npm, put `--` before any flag
(`npm run lepton -- package --verify`), because npm keeps flags for itself.

If something is missing, `npx @lepton-desk/cli info` says what, and how to install it.
[System requirements](https://lepton-desk.vercel.app/docs/requirements/) lists the Linux
distributions that have WPE WebKit 2.54.

Templates: vanilla, React, Vue, Svelte and Solid, and from 0.1.9 also Preact, Lit, Astro,
Next.js and Angular. All come in TypeScript; from 0.1.9 all but Angular come in JavaScript
too (in 0.1.8 only vanilla and React do). From 0.1.9 `leptos-rs` is a page written in Rust,
which also needs Rust and [Trunk](https://github.com/trunk-rs/trunk).

## How it works

A command is a Zig function in `src-lepton/main.zig`:

```zig
fn appName(state: *AppState, _: []const u8, out: []u8) core.webviewRegistry.HandlerError!usize {
    if (state.product.len > out.len) return error.TooLarge;
    @memcpy(out[0..state.product.len], state.product);
    return state.product.len;
}
```

It is registered in the same file as `app.name`, and `lepton.config.json` lets the page call
it:

```json
{ "permissions": ["app.name", "window.close"] }
```

The page calls it by that name:

```ts
import { invoke } from "@lepton-desk/api/core";

const name = new TextDecoder().decode(await invoke("app.name"));
```

- **Permissions are explicit.** The page can call only the commands listed there. A listed
  name that does not exist fails the build.
- **Names are checked.** Every build writes your commands' names to
  `src/lepton-commands.d.ts`, so a typo in the page is a type error.
- **Calls are binary.** Page and core exchange fixed-layout frames, not JSON.

More: [commands and events](https://lepton-desk.vercel.app/docs/commands/),
[configuration](https://lepton-desk.vercel.app/docs/configuration/),
[`@lepton-desk/api`](packages/api/README.md).

## What you get

- **Plugins** for files, the clipboard, system dialogs and system information. The page
  reaches only the folders you allow.
- **Record and replay.** `lepton record` saves every call the page makes and its reply;
  `lepton replay` runs them again and says what changed. A user's bug report becomes a test.
  File contents, paths and the clipboard are left out unless you ask for them.
- **Updates that keep your edits.** `lepton update` moves a project to a newer Lepton and
  merges its template files with your changes.
- **Desktop features:** notifications and downloads; from 0.1.9 also a single running copy,
  links that open your app, your own title bar and native menus.
- **Moving from Tauri® or Wails.** `lepton migrate` reports what the move takes. With `--into`
  it also makes the new project: the page copied, an empty Zig function for every command.
  *beta.3*
- **Icons.** `lepton icon` draws every size a package needs from one image. *beta.3*

Every command is in [The CLI](https://lepton-desk.vercel.app/docs/cli/).

## Platforms

| | Linux | Windows 10 and 11 *0.1.9* |
|---|---|---|
| Web engine | WPE WebKit 2.54+ | WebView2 |
| Without a web engine | OpenGL ES 3, or the CPU | Vulkan, Direct3D 11, OpenGL 3.3, or the CPU |
| Packages | `.tar.gz`, `.deb`, Arch; AppImage *beta.3* | `.zip`, `.msi`; `setup.exe` *beta.3* |
| Your own title bar | not yet on WPE WebKit | yes |

- **Servo** can replace WPE WebKit on Linux with `--servo`. It is experimental.
- **macOS and mobile** are not supported.
- **Nothing is signed yet**, so Windows shows its SmartScreen warning for an installer.
- **Memory:** on the Windows test machine a small packaged app used 69 MB with its page in
  WebView2 (7 processes), and 7 MB without a web engine (1 process).

Details: [packaging](https://lepton-desk.vercel.app/docs/packaging/),
[web features](https://lepton-desk.vercel.app/docs/web-features/).

## Contributing

[`CONTRIBUTING.md`](CONTRIBUTING.md) shows how to build Lepton from source and where things
are. Every change is in [`CHANGELOG.md`](CHANGELOG.md). Bugs and questions go to
[Issues](https://github.com/lepton-desk/lepton/issues); the output of `lepton info` helps.

## Name and logo

The licenses below cover the code, not the name. [`TRADEMARK.md`](TRADEMARK.md) says how you may
use **Lepton™** and its logo; "built with Lepton" is always fine. TAURI is a trademark of The
Tauri Programme within the Commons Conservancy; other names belong to their owners.

## License

MIT or Apache-2.0, at your option: [LICENSE-MIT](LICENSE-MIT), [LICENSE-APACHE](LICENSE-APACHE).
