#!/usr/bin/env node
// Whether `lepton migrate tauri` still knows Tauri: the names its packages export today
// against the ones its tables were written from (`tools/migrate-names.json`).
//
//   node tools/migrate-names.mjs            says what changed; exit code 1 when something did
//   node tools/migrate-names.mjs --write    records today's names, once the tables in
//                                           crates/cli/src/commands/migrate_tauri.rs are right
//
// It also stops at a name in the tables that neither Tauri 2 nor Tauri 1 exports: a typo
// there would otherwise never match and never be noticed.
//
// The packages are read in memory, checked against npm's integrity, and never run. Only
// what exists at run time is compared: types are not calls. `.github/workflows/
// migrate-names.yml` runs this every week.
import { createHash } from "node:crypto";
import { readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { gunzipSync } from "node:zlib";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const RECORD = join(root, "tools/migrate-names.json");
const TABLES = "crates/cli/src/commands/migrate_tauri.rs";
const REGISTRY = "https://registry.npmjs.org";

async function get(url) {
  for (let attempt = 1; ; attempt += 1) {
    try {
      const answer = await fetch(url, { signal: AbortSignal.timeout(20_000) });
      if (answer.ok) return answer;
      throw new Error(`${url}: ${answer.status}`);
    } catch (error) {
      if (attempt === 3) throw error;
      await new Promise((wake) => setTimeout(wake, 2_000 * attempt));
    }
  }
}

/** The files of an npm tarball: path without `package/`, and text. */
function* files(tar) {
  const text = (at, length) => tar.toString("utf8", at, at + length).replace(/\0.*$/s, "");
  for (let at = 0; at + 512 <= tar.length && tar[at] !== 0; ) {
    const size = Number.parseInt(text(at + 124, 12).trim() || "0", 8);
    const prefix = text(at + 345, 155);
    const name = (prefix ? `${prefix}/` : "") + text(at, 100);
    const type = String.fromCharCode(tar[at + 156]);
    if (type === "0" || type === "\0") {
      yield [name.replace(/^[^/]+\//, ""), tar.toString("utf8", at + 512, at + 512 + size)];
    }
    at += 512 + Math.ceil(size / 512) * 512;
  }
}

/** The run-time names an ES module exports. */
function exported(where, source) {
  const code = source.replace(/\/\*.*?\*\//gs, "").replace(/^\s*\/\/.*$/gm, "");
  if (/\bexport\s*\*(?!\s*as\b)/.test(code)) {
    throw new Error(`${where} has \`export *\`, which this script does not follow`);
  }
  const names = new Set();
  for (const [, list] of code.matchAll(/\bexport\s*\{([^}]*)\}/g)) {
    for (const entry of list.split(",")) {
      const name = entry
        .trim()
        .split(/\s+as\s+/)
        .at(-1);
      if (name && name !== "default") names.add(name);
    }
  }
  const declared = /\bexport\s+(?:async\s+)?(?:function\*?|class|const|let|var)\s+([\w$]+)/g;
  for (const [, name] of code.matchAll(declared)) names.add(name);
  return [...names].sort().join(" ");
}

/** `{ version, modules }` of one package, its modules named as the tables name them. */
async function read(name, about, version) {
  const { dist } = about.versions[version];
  const packed = Buffer.from(await (await get(dist.tarball)).arrayBuffer());
  const integrity = `sha512-${createHash("sha512").update(packed).digest("base64")}`;
  if (integrity !== dist.integrity) throw new Error(`${name}@${version} is not what npm lists`);
  const modules = {};
  for (const [path, source] of files(gunzipSync(packed))) {
    const module =
      name === "api" ? /^([\w-]+)\.js$/.exec(path)?.[1] : path === "dist-js/index.js" && name;
    if (!module || module === "index") continue;
    modules[name === "api" ? `api/${module}` : name] = exported(`${name}/${path}`, source);
  }
  if (!Object.values(modules).some((names) => names !== "")) {
    throw new Error(`no exported name was found in ${name}@${version}: its files moved`);
  }
  return { version, modules };
}

/** The tables' modules: where their names come from, and the names. */
function tables() {
  const source = readFileSync(join(root, TABLES), "utf8").replaceAll("\r\n", "\n");
  const block = /const MODULES: \[Module; (\d+)\] = \[\n(.*?)\n\];/s.exec(source);
  const parts = block?.[2].split(/^ {4}Module \{/m).slice(1) ?? [];
  if (!block || parts.length !== Number(block[1])) {
    throw new Error(`${TABLES}: MODULES is not written as this script reads it`);
  }
  return parts.map((part) => {
    const quoted = (text) => [...text.matchAll(/"((?:[^"\\]|\\.)*)"/g)].map((match) => match[1]);
    const same = /same: &\[(.*?)\]/s.exec(part)[1];
    const changed = part.slice(part.indexOf("changed:"));
    const first = [...changed.matchAll(/\(\s*"([^"]+)",/g)].map((match) => match[1]);
    return { from: quoted(/from: &\[(.*?)\]/s.exec(part)[1]), names: [...quoted(same), ...first] };
  });
}

const known = tables();
const packages = [
  "api",
  ...known.flatMap(({ from }) => from).filter((m) => m.startsWith("plugin-")),
];
const abouts = await Promise.all(
  packages.map(async (name) => (await get(`${REGISTRY}/@tauri-apps/${name}`)).json()),
);
const last1 = Object.keys(abouts[0].versions)
  .filter((version) => /^1\.\d+\.\d+$/.test(version))
  .sort((a, b) => a.localeCompare(b, "en", { numeric: true }))
  .at(-1);
const [first, ...latest] = await Promise.all([
  read("api", abouts[0], last1),
  ...packages.map((name, index) => read(name, abouts[index], abouts[index]["dist-tags"].latest)),
]);

const next = abouts[0]["dist-tags"].next ?? "";
const now = {
  // `3 alpha`, `3 beta`, `3`: the day it changes is the day to look, not every release.
  next: /^(\d+)[\d.]*(?:-([a-z]+))?/.exec(next)?.slice(1).filter(Boolean).join(" ") ?? "none",
  packages: Object.fromEntries(
    latest.map(({ version, modules }, index) => [packages[index], { version, modules }]),
  ),
};
const all = Object.assign({}, ...latest.map(({ modules }) => modules));

const has = (names, name) => names?.split(" ").includes(name) ?? false;
const typos = known.flatMap(({ from, names }) =>
  names
    .filter((name) => !from.some((m) => has(all[m], name) || has(first.modules[m], name)))
    .map((name) => `${from.join(", ")}: \`${name}\` is in the table and in no Tauri`),
);

const changes = [];
if (process.argv.includes("--write")) {
  writeFileSync(RECORD, `${JSON.stringify(now, null, 2)}\n`);
  console.log("recorded in tools/migrate-names.json");
} else {
  const then = JSON.parse(readFileSync(RECORD, "utf8"));
  const inTables = new Set(
    known.flatMap(({ from, names }) => from.flatMap((m) => names.map((n) => `${m} ${n}`))),
  );
  if (then.next !== now.next)
    changes.push(`the version to come: ${then.next} → ${now.next} (${next})`);
  for (const name of packages) {
    const [old, own] = [then.packages[name], now.packages[name]];
    if (!old) {
      changes.push(`${name}: not recorded yet`);
      continue;
    }
    if (old.version.split(".")[0] !== own.version.split(".")[0]) {
      changes.push(`${name}: a new major version, ${old.version} → ${own.version}`);
    }
    for (const module of new Set([...Object.keys(old.modules), ...Object.keys(own.modules)])) {
      const [was, is] = [old, own].map(
        ({ modules }) => modules[module]?.split(" ").filter(Boolean) ?? [],
      );
      for (const added of is.filter((n) => !was.includes(n))) {
        changes.push(`${module}: \`${added}\` is new in ${own.version}`);
      }
      for (const gone of was.filter((n) => !is.includes(n))) {
        const table = inTables.has(`${module} ${gone}`) ? "; the table names it" : "";
        changes.push(`${module}: \`${gone}\` is gone in ${own.version}${table}`);
      }
    }
  }
}

const versions = latest.map(({ version }, index) => `${packages[index]} ${version}`).join(", ");
console.log(`read: ${versions}; Tauri 1: api ${last1}; to come: ${next || "none"}`);
for (const line of [...typos, ...changes]) {
  console.log(process.env.GITHUB_ACTIONS ? `::error::${line}` : `  ${line}`);
}
if (typos.length + changes.length > 0) {
  console.log(`\nlook at the tables in ${TABLES}, then: node tools/migrate-names.mjs --write`);
  process.exitCode = 1;
} else {
  console.log("nothing changed: the tables name what Tauri exports");
}
