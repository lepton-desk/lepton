#!/usr/bin/env node
// Whether `lepton migrate wails` still knows Wails: the names a page can call today against
// the ones its tables were written from (`tools/migrate-names-wails.json`).
//
//   node tools/migrate-names-wails.mjs            says what changed; exit code 1 when
//                                                 something did
//   node tools/migrate-names-wails.mjs --write    records today's names, once the tables in
//                                                 crates/cli/src/commands/migrate_wails_names.rs
//                                                 are right
//
// Wails 3's page takes `@wailsio/runtime` from npm; Wails 2 writes its own `runtime.d.ts`,
// read here from the tag of the last version. Both ways are held: a name Wails has and the
// tables do not is said too, and so is a name only the tables have. Nothing is run.
import { readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { get, packed, REGISTRY } from "./npm-names.mjs";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const RECORD = join(root, "tools/migrate-names-wails.json");
const TABLES = "crates/cli/src/commands/migrate_wails_names.rs";
const MODULE = "github.com/wailsapp/wails";

/** The objects of `@wailsio/runtime` that are a module of functions, by their file. */
const OBJECTS = {
  application: "Application",
  browser: "Browser",
  calls: "Call",
  clipboard: "Clipboard",
  dialogs: "Dialogs",
  events: "Events",
  flags: "Flags",
  screens: "Screens",
  system: "System",
  wml: "WML",
};

/** The last version of a major, as Go's module proxy has it; `null` when there is none. */
async function released(major) {
  const answer = await fetch(`https://proxy.golang.org/${MODULE}/v${major}/@latest`, {
    signal: AbortSignal.timeout(20_000),
  });
  if (answer.status === 404 || answer.status === 410) return null;
  if (!answer.ok) throw new Error(`Go's proxy on Wails ${major}: ${answer.status}`);
  // A major that never was is an empty answer, not always a 404.
  const text = await answer.text();
  return text === "" ? null : JSON.parse(text).Version;
}

const unique = (names) => [...new Set(names)].sort();
const declared = (text) =>
  [...text.matchAll(/^export (?:declare )?function (\w+)/gm)].map((match) => match[1]);

async function second() {
  const version = await released(2);
  if (!version) throw new Error("Go's proxy names no Wails 2");
  const path = "v2/internal/frontend/runtime/wrapper/runtime.d.ts";
  const url = `https://raw.githubusercontent.com/wailsapp/wails/${version}/${path}`;
  return { version, names: unique(declared(await (await get(url)).text())) };
}

async function third() {
  const about = await (await get(`${REGISTRY}/@wailsio/runtime`)).json();
  const version = about["dist-tags"].latest;
  const names = [];
  for (const [path, text] of await packed("runtime", about, version)) {
    const file = /^types\/(\w+)\.d\.ts$/.exec(path)?.[1];
    if (file in OBJECTS) names.push(...declared(text).map((name) => `${OBJECTS[file]}.${name}`));
    if (file === "window") {
      for (const [, name] of text.matchAll(/^ {4}([A-Z]\w+)\(/gm)) names.push(`Window.${name}`);
    }
    if (file === "index") {
      // The objects themselves: a new one is a new thing to look at.
      const list = /export \{ (Application,[^}]*) \}/.exec(text)?.[1] ?? "";
      names.push(...list.split(", ").filter((name) => !name.startsWith("type ")));
    }
  }
  return { version, names: unique(names) };
}

/** The names of one table of `migrate_wails_names.rs`. */
function table(name) {
  const source = readFileSync(join(root, TABLES), "utf8").replaceAll("\r\n", "\n");
  const block = new RegExp(`pub const ${name}: [^=]*= &\\[\n(.*?)\n\\];`, "s").exec(source)?.[1];
  if (!block) throw new Error(`${TABLES}: ${name} is not written as this script reads it`);
  return [...block.matchAll(/\(\s*"([^"]+)",\s*Effort::/g)].map((match) => match[1]);
}

const [two, three, newer] = await Promise.all([second(), third(), released(4)]);
const now = { newer: newer ?? "none", two, three };
for (const [major, { names }] of Object.entries({ 2: two, 3: three })) {
  if (names.length < 50)
    throw new Error(`only ${names.length} names in Wails ${major}: they moved`);
}

const problems = [];
const known = { two: table("SECOND"), three: table("THIRD") };
// `Screens.` in the table is every member; an object has its members, not itself.
const covered = (names, name) =>
  names.some((k) => k === name || (k.endsWith(".") && `${name}.`.startsWith(k))) ||
  (!name.includes(".") && names.some((k) => k.startsWith(`${name}.`)));
// Exported from a module of its own, and from another one, which are not read above.
const elsewhere = ["Events.Types", "CancellablePromise"];
for (const [which, { version, names }] of Object.entries({ two, three })) {
  for (const name of names.filter((name) => !covered(known[which], name))) {
    problems.push(`Wails ${version}: \`${name}\` is not in the table`);
  }
  for (const name of known[which]) {
    const found = names.some((n) => n === name || (name.endsWith(".") && `${n}.`.startsWith(name)));
    if (!found && !elsewhere.includes(name)) {
      problems.push(`Wails ${version}: \`${name}\` is in the table and not in Wails`);
    }
  }
}

if (process.argv.includes("--write")) {
  writeFileSync(RECORD, `${JSON.stringify(now, null, 2)}\n`);
  console.log("recorded in tools/migrate-names-wails.json");
} else {
  const then = JSON.parse(readFileSync(RECORD, "utf8"));
  if (then.newer !== now.newer) problems.push(`a new major version: Wails ${now.newer}`);
  for (const which of ["two", "three"]) {
    const [was, is] = [then[which].names, now[which].names];
    const { version } = now[which];
    for (const name of is.filter((n) => !was.includes(n))) {
      problems.push(`\`${name}\` is new in Wails ${version}`);
    }
    for (const name of was.filter((n) => !is.includes(n))) {
      problems.push(`\`${name}\` is gone in Wails ${version}`);
    }
  }
}

console.log(`read: Wails ${two.version}, @wailsio/runtime ${three.version}; newer: ${now.newer}`);
for (const line of problems) {
  console.log(process.env.GITHUB_ACTIONS ? `::error::${line}` : `  ${line}`);
}
if (problems.length > 0) {
  console.log(
    `\nlook at the tables in ${TABLES}, then: node tools/migrate-names-wails.mjs --write`,
  );
  process.exitCode = 1;
} else {
  console.log("nothing changed: the tables name what Wails has");
}
