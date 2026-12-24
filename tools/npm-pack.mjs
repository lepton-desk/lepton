#!/usr/bin/env node
// Packs every npm package of this version into one directory, in the order they are
// published, with `packages.json` beside them: the version, the commit, and each file's
// name and integrity. The `npm-packages` workflow runs it on Linux after
// `tools/npm-preflight.sh`, so the Linux programs keep their executable bit;
// `tools/npm-publish.mjs` publishes the result from any machine.
//
//   node tools/npm-pack.mjs <directory>
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

// What a package needs goes before it: the platform binaries before `cli`, `api` before
// the plugins, `cli` before `create-lepton-app`. Beside each, what is not in git and must
// have been built or staged.
const PACKAGES = [
  ["cli-win32-x64", "bin/lepton.exe"],
  ["cli-linux-x64", "bin/lepton"],
  ["cli", "bin/lepton.js"],
  ["api", "dist/core.js"],
  ["plugin-os", "dist/index.js"],
  ["plugin-clipboard", "dist/index.js"],
  ["plugin-fs", "dist/index.js"],
  ["plugin-dialog", "dist/index.js"],
  ["servo-linux-x64", "lib/liblepton_servo.so"],
  ["appimage-runtime-linux-x64", "runtime-x86_64"],
  ["setup-windows-x64", "setup.exe"],
  ["create-lepton-app", "bin/create.js"],
];

const root = join(dirname(fileURLToPath(import.meta.url)), "..");

function fail(message) {
  console.error(`npm-pack: ${message}`);
  process.exit(1);
}

if (!process.argv[2]) fail("usage: node tools/npm-pack.mjs <directory>");
if (process.platform === "win32") {
  fail("pack on Linux (the npm-packages workflow): Windows has no executable bit to keep");
}
const out = resolve(process.argv[2]);
mkdirSync(out, { recursive: true });

const packages = [];
let version;
for (const [directory, needed] of PACKAGES) {
  const path = join(root, "packages", directory);
  const manifest = JSON.parse(readFileSync(join(path, "package.json"), "utf8"));
  version ??= manifest.version;
  if (manifest.version !== version) fail(`${manifest.name} is ${manifest.version}, not ${version}`);
  if (!existsSync(join(path, needed))) fail(`${manifest.name} has no ${needed}: build or stage it`);
  const file = `${manifest.name.replace("@", "").replace("/", "-")}-${version}.tgz`;
  execFileSync("npm", ["pack", "--silent", "--pack-destination", out], {
    cwd: path,
    stdio: ["ignore", "ignore", "inherit"],
  });
  const bytes = readFileSync(join(out, file));
  const integrity = `sha512-${createHash("sha512").update(bytes).digest("base64")}`;
  packages.push({ name: manifest.name, file, integrity });
  console.log(`${file}  ${bytes.length} bytes  ${integrity}`);
}

const commit = execFileSync("git", ["rev-parse", "HEAD"], { cwd: root, encoding: "utf8" }).trim();
writeFileSync(
  join(out, "packages.json"),
  `${JSON.stringify({ version, commit, packages }, null, 2)}\n`,
);
console.log(`packed ${packages.length} packages of ${version} from ${commit.slice(0, 7)}`);
