// The taskbar's state as the core reads it: the bytes `taskbar.zig`'s own test uses, so
// the two ends agree.
import assert from "node:assert/strict";
import { test } from "node:test";
import { encodeTaskbar } from "../src/payloads.ts";

test("a taskbar state is encoded as the core reads it", () => {
  assert.deepEqual([...encodeTaskbar({ count: 12, progress: 0.4 })], [12, 0, 0, 0, 0x90, 0x01]);
  assert.deepEqual([...encodeTaskbar({})], [0, 0, 0, 0, 0xff, 0xff]);
  assert.deepEqual([...encodeTaskbar({ progress: "busy" })], [0, 0, 0, 0, 0xfe, 0xff]);
  assert.deepEqual([...encodeTaskbar({ progress: 0 })], [0, 0, 0, 0, 0, 0]);
  assert.deepEqual([...encodeTaskbar({ progress: 1 })], [0, 0, 0, 0, 0xe8, 0x03]);
});

test("a state the core would refuse is refused here first", () => {
  assert.throws(() => encodeTaskbar({ count: -1 }), RangeError);
  assert.throws(() => encodeTaskbar({ count: 1.5 }), RangeError);
  assert.throws(() => encodeTaskbar({ progress: 1.2 }), RangeError);
  assert.throws(() => encodeTaskbar({ progress: Number.NaN }), RangeError);
});
