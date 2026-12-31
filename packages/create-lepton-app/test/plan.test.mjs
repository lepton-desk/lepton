import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { coloured, manager, missing, newArguments, parse } from "../lib/plan.js";

test("the first bare word is the name; flag values are not", () => {
  const parsed = parse(["--template", "vue-ts", "Notes", "--plugins", "os,fs", "--no-install"]);
  assert.equal(parsed.name, "Notes");
  assert.equal(parsed.install, false);
  assert.deepEqual(parsed.rest, ["--template", "vue-ts", "--plugins", "os,fs"]);
  assert.deepEqual(newArguments("Notes", parsed), [
    "new",
    "Notes",
    "--template",
    "vue-ts",
    "--plugins",
    "os,fs",
  ]);
});

test("--wasm takes a language or nothing", () => {
  const rust = parse(["--wasm", "rust", "Notes"]);
  assert.equal(rust.name, "Notes");
  assert.deepEqual(rust.rest, ["--wasm", "rust"]);
  const plain = parse(["--wasm", "Notes"]);
  assert.equal(plain.name, "Notes");
  assert.deepEqual(newArguments("Notes", plain), ["new", "Notes", "--wasm", "--install"]);
});

test("install is the default and not repeated", () => {
  const parsed = parse(["Notes"]);
  assert.deepEqual(newArguments("Notes", parsed), ["new", "Notes", "--install"]);
  const explicit = parse(["Notes", "--install"]);
  assert.deepEqual(newArguments("Notes", explicit), ["new", "Notes", "--install"]);
  assert.equal(parse([]).name, undefined);
});

test("what lepton info reports missing is listed, and nothing when ready", () => {
  // The engine fields are Engine::json's; the real output is read in the next test.
  // These are Linux reports; Windows has its own test below.
  const engine = {
    webkit: "2.54.1",
    platform: true,
    legacy: false,
    cairo: true,
    xcb: true,
    ready: true,
  };
  const ready = JSON.stringify({
    tools: [{ name: "zig", version: "0.16.0", problem: null }],
    engine,
  });
  assert.deepEqual(missing(ready, "linux"), []);
  const lacking = JSON.stringify({
    tools: [{ name: "zig", version: null, problem: "Missing" }],
    engine: { webkit: null, platform: false, legacy: false, cairo: true, xcb: false, ready: false },
  });
  assert.deepEqual(missing(lacking, "linux"), [
    "zig: not usable (Missing)",
    "WPE WebKit: not installed (`lepton info` says how to get it)",
    "xcb: missing",
  ]);
  const noPlatform = JSON.stringify({
    engine: {
      webkit: "2.52.3",
      platform: false,
      legacy: false,
      cairo: true,
      xcb: true,
      ready: false,
    },
  });
  assert.deepEqual(missing(noPlatform, "linux"), [
    "WPE WebKit 2.52.3: wpe-platform-2.0 is missing",
  ]);
  assert.equal(missing("not json").length, 1);
});

test("on Windows a missing engine is WebView2, never WPE", () => {
  const windows = (webview2) =>
    JSON.stringify({
      engine: {
        webkit: null,
        platform: false,
        legacy: false,
        cairo: false,
        xcb: false,
        webview2,
        ready: webview2 !== null,
      },
    });
  assert.deepEqual(missing(windows("155.0.4283.62"), "win32"), []);
  const lines = missing(windows(null), "win32");
  assert.equal(lines.length, 1);
  assert.match(lines[0], /^WebView2 runtime: not found/);
  assert.ok(!lines.some((line) => line.includes("WPE")), lines.join("\n"));
});

test("the real lepton info --json is read, and agrees with its own ready", () => {
  // 0.1.5 was published reading an engine shape the CLI no longer printed: the hand-written
  // report above had drifted from the real one. This one comes from the binary.
  const binary = process.env.LEPTON_BINARY;
  if (binary === undefined) return;
  const json = execFileSync(binary, ["info", "--json"], { encoding: "utf8" });
  const report = JSON.parse(json);
  assert.deepEqual(Object.keys(report.engine).sort(), [
    "cairo",
    "legacy",
    "platform",
    "ready",
    "webkit",
    "webview2",
    "xcb",
  ]);
  const engineLines = missing(json).filter(
    (line) => !report.tools.some((tool) => line.startsWith(`${tool.name}:`)),
  );
  assert.equal(engineLines.length === 0, report.engine.ready);
});

test("the manager that started the command is named", () => {
  assert.equal(manager("yarn/1.22.22 npm/? node/v26.11.1 linux x64"), "yarn");
  assert.equal(manager("bun/1.4.4 npm/? node/v24"), "bun");
  assert.equal(manager(undefined), "npm");
});

test("the flags passed through are the ones lepton new accepts", () => {
  // Every valued flag `parse` knows must exist on the real CLI, or a value would be
  // taken for the project name on one side and refused on the other.
  const binary = process.env.LEPTON_BINARY;
  if (binary === undefined) return;
  const help = execFileSync(binary, ["new", "--help"], { encoding: "utf8" });
  const source = readFileSync(fileURLToPath(new URL("../lib/plan.js", import.meta.url)), "utf8");
  const listed = /const valued = new Set\(\[([^\]]*)\]/s.exec(source)?.[1] ?? "";
  for (const flag of listed.matchAll(/"(--[a-z-]+)"/g)) assert.match(help, new RegExp(flag[1]));
});

test("without a name, lepton new is left to ask", () => {
  assert.deepEqual(newArguments(undefined, parse(["--template", "vue-ts"])), [
    "new",
    "--template",
    "vue-ts",
    "--install",
  ]);
});

test("colour follows NO_COLOR, FORCE_COLOR and the terminal", () => {
  assert.equal(coloured({ NO_COLOR: "1", FORCE_COLOR: "1" }, true), false);
  assert.equal(coloured({ FORCE_COLOR: "1" }, false), true);
  assert.equal(coloured({ TERM: "xterm-kitty" }, true), true);
  assert.equal(coloured({ TERM: "dumb" }, true), false);
  assert.equal(coloured({}, false), false);
});
