/**
 * `@lepton-desk/api/permission` — answering what the page asks the engine for.
 *
 * When `lepton.config.json` sets a kind to `"ask"` in `webPermissions`
 * (`"webPermissions": { "camera": "ask" }`), the request comes here instead of being
 * decided: `onPermissionRequest(permissionPrompt())` asks in a ready-made dialog, or show
 * your own prompt and return whether to allow it. `"allow"` and `"deny"`
 * never reach the page, and a kind not listed is denied. Answering needs
 * `permission.respond` in `permissions`; a request nobody answers is denied after a
 * minute.
 *
 * WPE WebKit and WebView2 ask; Servo has none of these features on, so nothing asks there.
 *
 * @module
 */

import { InvokeError, invoke } from "./core.ts";
import { listen, type UnlistenFn } from "./event.ts";
import { decodePermissionExpired, decodePermissionRequest } from "./payloads.ts";
import { decider, type PromptOptions, pageText, showDialog } from "./prompt.ts";

export type { PromptOptions, PromptText } from "./prompt.ts";

/** What `webPermissions` can name. */
export type PermissionKind =
  | "notifications"
  | "camera"
  | "microphone"
  | "geolocation"
  | "pointer-lock"
  | "device-info"
  | "media-keys"
  | "storage-access"
  | "xr";

export interface PermissionRequest {
  readonly id: number;
  /** One kind, or two for a page asking for camera and microphone at once. */
  readonly kinds: readonly PermissionKind[];
  /**
   * The origin that asks (`https://example.org`): another than `location.origin` is a page
   * in a frame. Only WebView2 tells it; absent on WPE WebKit, and when it is very long.
   */
  readonly origin?: string;
  /** Aborted when the minute is up and the request was denied: take the prompt away. */
  readonly signal: AbortSignal;
}

/** Answers request `id`. Rejects with `failed` when it is no longer waiting. */
export async function respond(id: number, allow: boolean): Promise<void> {
  const argument = new Uint8Array(5);
  new DataView(argument.buffer).setUint32(0, id, true);
  argument[4] = allow ? 1 : 0;
  await invoke("permission.respond", argument);
}

/**
 * Calls `decide` for every request set to `"ask"` and answers with what it returns. When
 * `decide` throws or rejects, the request is denied at once and the error is reported as an
 * uncaught one (`reportError`). An answer after the minute is dropped.
 */
export async function onPermissionRequest(
  decide: (request: PermissionRequest) => boolean | Promise<boolean>,
): Promise<UnlistenFn> {
  const waiting = new Map<number, AbortController>();
  const answer = async (request: PermissionRequest): Promise<void> => {
    let allow = false;
    try {
      allow = await decide(request);
    } catch (error) {
      reportError(error);
    }
    waiting.delete(request.id);
    await respondIfWaiting(request.id, allow);
  };
  const stopExpired = await listen("permission.expired", (event) => {
    const id = decodePermissionExpired(event);
    if (id === undefined) return;
    waiting.get(id)?.abort();
    waiting.delete(id);
  });
  const stopRequests = await listen("permission.request", (event) => {
    const request = decodePermissionRequest(event);
    if (request === undefined) return;
    const expired = new AbortController();
    waiting.set(request.id, expired);
    void answer({ ...request, signal: expired.signal });
  });
  return () => {
    stopRequests();
    stopExpired();
  };
}

/**
 * The ready-made prompt: `await onPermissionRequest(permissionPrompt())`. A dialog in the
 * page, light or dark as the system is, in Turkish or English, that says who asks for what.
 * One at a time, the others wait; "Don't allow" has the focus and Esc denies; it goes away
 * when the request's minute is up.
 */
export function permissionPrompt(
  options: PromptOptions = {},
): (request: PermissionRequest) => Promise<boolean> {
  return decider(options, showDialog, options.text ?? pageText);
}

/** {@link respond}, except that a request no longer waiting (its minute was up) is fine. */
async function respondIfWaiting(id: number, allow: boolean): Promise<void> {
  try {
    await respond(id, allow);
  } catch (error) {
    if (!(error instanceof InvokeError && error.reason === "failed")) throw error;
  }
}
