/**
 * `@lepton-desk/api/app` — what the application was opened with.
 *
 * An application runs once per user. A second start (a deep link such as
 * `myapp://open/7`, a file opened from the desktop) hands its arguments to the running
 * copy and ends; the running copy's page hears of it through {@link onOpened}. The
 * arguments of this start are {@link launchArgs}.
 *
 * Both are an `invoke` of `app.args`, which must be listed under `permissions` in
 * `lepton.config.json` (a new project lists it; a recording keeps its bytes masked). A
 * scheme the application opens is listed under `deepLinks`.
 *
 * {@link keep} entrusts unfinished work to the core and {@link kept} gives it back after
 * the page ended by itself and was opened again; both need `app.keep` under `permissions`.
 *
 * Who the application is — its name, version and identifier — is {@link info}.
 *
 * @module
 */

import { invoke } from "./core.ts";
import { listen, type UnlistenFn } from "./event.ts";
import { identity } from "./identity.ts";
import { decodeKept, encodeKept } from "./payloads.ts";

/** Who the application is, from `lepton.config.json`. */
export interface AppInfo {
  /** `productName`: the name a title bar the page draws itself shows. */
  readonly name: string;
  /** `version`. */
  readonly version: string;
  /** `identifier`, as the desktop knows the application. */
  readonly identifier: string;
}

/**
 * Who the application is. Fixed for the run: the core writes it into the page before
 * the page's own scripts run, so this asks nothing, needs no permission and returns at
 * once. Throws outside a Lepton window, and under a core from before it (`lepton update`
 * brings the project's core and `main.zig` up to date).
 */
export function info(): AppInfo {
  const app = identity();
  if (app === undefined) {
    throw new Error(
      "info() needs a Lepton window whose core writes __lepton.app (0.1.9-beta.3 or newer)",
    );
  }
  return Object.freeze({ name: app.name, version: app.version, identifier: app.identifier });
}

/** NUL-ended arguments, as the core packs them. */
function unpack(bytes: Uint8Array): string[] {
  const text = new TextDecoder().decode(bytes);
  const parts = text.split("\0");
  parts.pop();
  return parts;
}

/** The arguments this start was given after the program's own. */
export async function launchArgs(): Promise<string[]> {
  return unpack(await invoke("app.args"));
}

/**
 * Calls `handler` with the arguments of every later start of the application, from now
 * on. Resolves with a function that stops listening.
 */
export async function onOpened(handler: (args: string[]) => void): Promise<UnlistenFn> {
  return listen("app.opened", (event) => {
    void invoke("app.args", event.payload).then(
      (bytes) => handler(unpack(bytes)),
      () => undefined,
    );
  });
}

/**
 * Entrusts `state` — a draft, an open document's name, a scroll position — to the core,
 * in place of what was kept before. It outlives this page: when the process that draws it
 * ends by itself, the core opens the page again and {@link kept} gives the state back. A
 * reload leaves it too. It stays in the application's memory, never on disk, and is gone
 * when the application ends.
 *
 * `state` is anything JSON can hold, up to 60 KB of it; `undefined` forgets what was kept.
 * Throws `TypeError` for a value JSON has no form for and `RangeError` for a larger one.
 * Needs `app.keep` under `permissions`.
 */
export async function keep(state: unknown): Promise<void> {
  await invoke("app.keep", encodeKept(state));
}

/**
 * What {@link keep} was last given in this run of the application, or `undefined`. The
 * type is the caller's word for it: a page loaded from a newer dev build may find what the
 * older one kept.
 */
export async function kept<T = unknown>(): Promise<T | undefined> {
  return decodeKept(await invoke("app.keep")) as T | undefined;
}
