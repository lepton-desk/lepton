// A permission request written by the core's real log with its own payload
// (`lepton-invoke-check permission-events`), read by `src/permission.ts`.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { decodePermissionExpired, decodePermissionRequest } from "../src/payloads.ts";
import { onPermissionRequest, type PermissionRequest } from "../src/permission.ts";
import { decodeEvents, type WireLayout } from "../src/wire.ts";

const tool = fileURLToPath(
  new URL("../../../zig/zig-out/bin/lepton-invoke-check", import.meta.url),
);
const layout = new Function(
  `return (${execFileSync(tool, ["layout"], { encoding: "utf8" })});`,
)() as WireLayout;

test("a request decodes with its id, kinds and origin, and its end with the id", () => {
  const events = decodeEvents(layout, new Uint8Array(execFileSync(tool, ["permission-events"])));
  assert.deepEqual(events.map(decodePermissionRequest), [
    { id: 5, kinds: ["camera", "microphone"] },
    { id: 6, kinds: ["geolocation"], origin: "https://maps.example" },
    undefined,
  ]);
  assert.deepEqual(events.map(decodePermissionExpired), [undefined, undefined, 6]);
});

/** A reply to `request` with `status` and no result, as the layout lays one out. */
function replyTo(request: Uint8Array, status: number): ArrayBuffer {
  const { invoke } = layout;
  const reply = new DataView(new ArrayBuffer(layout.wireHeaderBytes + invoke.replyBytes));
  const asked = new DataView(request.buffer, request.byteOffset);
  reply.setUint16(layout.wireProtocolOffset, layout.protocol, true);
  reply.setUint16(layout.wireKindOffset, invoke.kindReply, true);
  const body = layout.wireHeaderBytes;
  const sequence = asked.getBigUint64(invoke.headerSequenceOffset, true);
  reply.setBigUint64(body + invoke.replySequenceOffset, sequence, true);
  reply.setUint32(body + invoke.replyStatusOffset, status, true);
  reply.setUint32(body + invoke.replyResultOffOffset, invoke.replyBytes, true);
  return reply.buffer as ArrayBuffer;
}

test("a handler that throws denies at once; one too late is told and does no harm", async () => {
  const frames = new Uint8Array(execFileSync(tool, ["permission-events"]));
  const failed = Number(
    Object.entries(layout.invoke.statuses).find(([, name]) => name === "failed")?.[0],
  );
  const answers: [id: number, allow: number][] = [];
  const reported: unknown[] = [];
  let polls = 0;
  const realFetch = globalThis.fetch;
  const fakeFetch = (url: string, options?: RequestInit): Promise<Response> => {
    if (options?.method === "POST") {
      const request = options.body as Uint8Array;
      const argument = new DataView(request.buffer, request.byteOffset + request.byteLength - 5);
      const id = argument.getUint32(0, true);
      answers.push([id, argument.getUint8(4)]);
      // 6 was denied by the core when its minute was up: no longer waiting.
      return Promise.resolve(new Response(replyTo(request, id === 6 ? failed : 0)));
    }
    if (url.endsWith("after=latest")) return Promise.resolve(new Response(new Uint8Array(8)));
    polls += 1;
    if (polls === 1) return Promise.resolve(new Response(frames));
    return new Promise((resolve) => setTimeout(() => resolve(new Response(null)), 5));
  };
  // A page has it; Node does not.
  Reflect.set(globalThis, "reportError", (error: unknown) => reported.push(error));
  Reflect.set(globalThis, "__lepton", { layout });
  Reflect.set(globalThis, "fetch", fakeFetch);
  let stop: (() => void) | undefined;
  try {
    const expired = new Promise<PermissionRequest>((resolve) => {
      const decide = (request: PermissionRequest): boolean | Promise<boolean> => {
        if (request.id === 5) throw new Error("no dialog");
        return new Promise((allow) => {
          request.signal.addEventListener("abort", () => {
            allow(true);
            resolve(request);
          });
        });
      };
      void onPermissionRequest(decide).then((unlisten) => {
        stop = unlisten;
      });
    });
    assert.equal((await expired).origin, "https://maps.example");
    await new Promise((wake) => setTimeout(wake, 20));
    assert.deepEqual(answers, [
      [5, 0],
      [6, 1],
    ]);
    // The handler's own error, and not the late answer's (Node fails the test on that one).
    assert.deepEqual(
      reported.map((error) => (error as Error).message),
      ["no dialog"],
    );
  } finally {
    stop?.();
    await new Promise((wake) => setTimeout(wake, 20));
    Reflect.deleteProperty(globalThis, "reportError");
    Reflect.set(globalThis, "fetch", realFetch);
    Reflect.deleteProperty(globalThis, "__lepton");
  }
});

test("other events are not permission requests", () => {
  const events = decodeEvents(layout, new Uint8Array(execFileSync(tool, ["events"])));
  assert.equal(decodePermissionRequest(events[0] as (typeof events)[0]), undefined);
});
