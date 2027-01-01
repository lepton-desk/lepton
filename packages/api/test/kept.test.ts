// What `keep` sends and `kept` reads, as `kept.zig` takes and answers it.
import assert from "node:assert/strict";
import { test } from "node:test";
import { decodeKept, encodeKept } from "../src/payloads.ts";

test("a state is sent as one byte and its JSON, and read back whole", () => {
  const state = { taslak: "ğüşİ", satir: 12 };
  const bytes = encodeKept(state);
  assert.equal(bytes[0], 1);
  assert.deepEqual(decodeKept(bytes.subarray(1)), state);
  assert.deepEqual(decodeKept(encodeKept(null).subarray(1)), null);
});

test("undefined forgets, and nothing kept reads as undefined", () => {
  assert.deepEqual([...encodeKept(undefined)], [0]);
  assert.equal(decodeKept(new Uint8Array(0)), undefined);
});

test("what the core could not hold is refused before it is sent", () => {
  assert.throws(() => encodeKept(() => 1), TypeError);
  assert.equal(encodeKept("x".repeat(60 * 1024 - 2)).length, 60 * 1024 + 1);
  assert.throws(() => encodeKept("x".repeat(60 * 1024 - 1)), RangeError);
});
