/**
 * The bytes of built-in commands and events: window state bits, a native menu, download
 * and permission events. Internal, for the public modules beside it; their layouts are
 * the core's (`menu.zig`, `downloads.zig`, `permissions.zig`) and may change with it.
 *
 * @module
 */

import type { DownloadEvent } from "./download.ts";
import type { LeptonEvent } from "./event.ts";
import type { PermissionKind, PermissionRequest } from "./permission.ts";
import type { MenuItem, TaskbarState, WindowState } from "./window.ts";
import { wireLayout } from "./wire.ts";

/** Turns state bits into a `WindowState`, with the bit values the core supplies. */
export function decodeState(bits: number): WindowState {
  const layout = wireLayout();
  if (layout === undefined) throw new Error("not running inside a Lepton window");
  const shape = layout.events.windowState;
  return {
    maximized: (bits & shape.maximized) !== 0,
    fullscreen: (bits & shape.fullscreen) !== 0,
    active: (bits & shape.active) !== 0,
  };
}

const menuFlag = { separator: 1, disabled: 2, checked: 4 } as const;

/** The items as the core reads them (`zig/src/render/webview/menu.zig`). */
export function encodeMenu(items: readonly MenuItem[]): Uint8Array {
  if (items.length === 0 || items.length > 64) throw new RangeError("a menu has 1 to 64 items");
  const utf8 = new TextEncoder();
  const parts: number[] = [items.length];
  for (const item of items) {
    if ("separator" in item) {
      parts.push(0, 0, menuFlag.separator, 0, 0);
      continue;
    }
    if (!Number.isInteger(item.id) || item.id < 1 || item.id > 0xffff) {
      throw new RangeError(`menu item "${item.label}" needs an id from 1 to 65535`);
    }
    const label = utf8.encode(item.label);
    if (label.length === 0 || label.length > 256) {
      throw new RangeError("a menu label is 1 to 256 bytes");
    }
    const flags = (item.disabled ? menuFlag.disabled : 0) | (item.checked ? menuFlag.checked : 0);
    parts.push(
      item.id & 0xff,
      item.id >> 8,
      flags,
      label.length & 0xff,
      label.length >> 8,
      ...label,
    );
  }
  return Uint8Array.from(parts);
}

/** The state as the core reads it (`zig/src/render/webview/taskbar.zig`). */
export function encodeTaskbar({ count = 0, progress }: TaskbarState): Uint8Array {
  if (!Number.isInteger(count) || count < 0 || count > 0xffffffff) {
    throw new RangeError("a taskbar count is a whole number, 0 or more");
  }
  let thousandths = 0xffff;
  if (progress === "busy") thousandths = 0xfffe;
  else if (progress !== undefined) {
    if (!(progress >= 0 && progress <= 1)) throw new RangeError("a taskbar progress is 0 to 1");
    thousandths = Math.round(progress * 1000);
  }
  const view = new DataView(new ArrayBuffer(6));
  view.setUint32(0, count, true);
  view.setUint16(4, thousandths, true);
  return new Uint8Array(view.buffer);
}

const kinds = {
  "download.started": "started",
  "download.progress": "progress",
  "download.finished": "finished",
  "download.failed": "failed",
} as const;

/** Reads one `download.*` event's payload; `undefined` for any other event. */
export function decodeDownload(event: LeptonEvent): DownloadEvent | undefined {
  const kind = kinds[event.name as keyof typeof kinds];
  if (kind === undefined) return undefined;
  const bytes = event.payload;
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  const id = view.getUint32(0, true);
  if (kind === "progress") {
    return {
      kind,
      id,
      received: Number(view.getBigUint64(8, true)),
      expected: Number(view.getBigUint64(16, true)),
    };
  }
  const text = new TextDecoder().decode(bytes.subarray(4));
  if (kind === "started") return { kind, id, name: text };
  if (kind === "finished") return { kind, id, path: text };
  return { kind, id, message: text };
}

/** The four `download.*` event names. */
export const downloadEvents = Object.keys(kinds) as (keyof typeof kinds)[];

/** Reads a `permission.request` event; `undefined` for any other event. */
export function decodePermissionRequest(
  event: LeptonEvent,
): Omit<PermissionRequest, "signal"> | undefined {
  if (event.name !== "permission.request") return undefined;
  const bytes = event.payload;
  const id = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength).getUint32(0, true);
  const [kinds = "", origin] = new TextDecoder().decode(bytes.subarray(4)).split("\0");
  const request = { id, kinds: kinds.split(",") as PermissionKind[] };
  return origin === undefined ? request : { ...request, origin };
}

/** The id a `permission.expired` event names; `undefined` for any other event. */
export function decodePermissionExpired(event: LeptonEvent): number | undefined {
  if (event.name !== "permission.expired") return undefined;
  const bytes = event.payload;
  return new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength).getUint32(0, true);
}

/** The largest state `app.keep` takes, in bytes of JSON (`kept.zig`). */
const maxKept = 60 * 1024;

/** `app.keep`'s argument: 1 and the state as JSON, or 0 to forget (`kept.zig`). */
export function encodeKept(state: unknown): Uint8Array {
  if (state === undefined) return new Uint8Array([0]);
  const text: string | undefined = JSON.stringify(state);
  if (text === undefined) throw new TypeError("keep() takes what JSON can hold");
  const json = new TextEncoder().encode(text);
  if (json.length > maxKept) {
    throw new RangeError(`keep() takes up to ${maxKept} bytes of JSON, got ${json.length}`);
  }
  const bytes = new Uint8Array(json.length + 1);
  bytes[0] = 1;
  bytes.set(json, 1);
  return bytes;
}

/** `app.keep`'s answer: the JSON kept, or nothing. */
export function decodeKept(bytes: Uint8Array): unknown {
  return bytes.length === 0 ? undefined : JSON.parse(new TextDecoder().decode(bytes));
}
