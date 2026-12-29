#!/usr/bin/env node
// Publishes the packages the `npm-packages` workflow built and tested from this commit,
// from any machine: nothing is built here, so neither Linux nor Windows is needed for it.
//
//   node tools/npm-publish.mjs                  what would be published; publishes nothing
//   node tools/npm-publish.mjs --publish        publishes, with this machine's npm login
//   node tools/npm-publish.mjs --latest         what `npm install` would give from now on;
//                                               with --publish, points `latest` at it
//   node tools/npm-publish.mjs --dir <path>     an artifact already downloaded
//   ... --otp=<code>                            passed on to npm
//
// The files must be from HEAD and match the integrity `tools/npm-pack.mjs` wrote. A package
// already on npm with the same integrity is passed over, so a publish that stopped half way
// is continued by running it again; one with another integrity stops everything before
// anything is published.
//
// `--latest` is a step of its own, after the packages were tried from npm: a beta is
// published under `beta` and reaches nobody who did not ask. 0.1.9-beta.3 then becomes
// `latest`, because 0.1.8 before it has no Windows binary (`docs/yayin.md`, 4a).
import { execFileSync, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { existsSync, readFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";

const WORKFLOW = "npm-packages.yml";
const ARTIFACT = "npm-packages";
const root = join(dirname(fileURLToPath(import.meta.url)), "..");

function fail(message) {
  console.error(`npm-publish: ${message}`);
  process.exit(1);
}

/** The program's output; its own message is already on the terminal when it fails. */
function run(program, args) {
  const options = { cwd: root, encoding: "utf8", stdio: ["ignore", "pipe", "inherit"] };
  try {
    return execFileSync(program, args, options);
  } catch (error) {
    return fail(error.code === "ENOENT" ? `${program} is not installed` : `${program} failed`);
  }
}

/** npm is `npm.cmd` on Windows, which only a shell starts. */
const npm = (args, options) =>
  process.platform === "win32"
    ? spawnSync(`npm ${args.map((arg) => `"${arg}"`).join(" ")}`, { ...options, shell: true })
    : spawnSync("npm", args, options);

/** The directory of the successful run on `commit`, downloaded once. */
function download(commit) {
  const id = run("gh", [
    ...["run", "list", "--workflow", WORKFLOW, "--commit", commit, "--status", "success"],
    ...["--limit", "1", "--json", "databaseId", "--jq", ".[0].databaseId // empty"],
  ]).trim();
  if (!id) {
    fail(
      `no successful ${WORKFLOW} run on ${commit.slice(0, 7)}: push it, then \`gh workflow run ${WORKFLOW}\``,
    );
  }
  const target = join(root, "target", "npm", id);
  if (!existsSync(join(target, "packages.json"))) {
    console.log(`downloading run ${id}`);
    run("gh", ["run", "download", id, "-n", ARTIFACT, "-D", target]);
  }
  return target;
}

/** The integrity npm has for `name@version`; null when that version is not there. */
async function published(name, version) {
  const url = `https://registry.npmjs.org/${name.replace("/", "%2f")}/${version}`;
  const response = await fetch(url, { headers: { "cache-control": "no-cache" } });
  if (response.status === 404) return null;
  if (!response.ok) fail(`${url} answered ${response.status}`);
  return (await response.json()).dist.integrity;
}

/** The version `latest` names for `name`; undefined for a package npm does not have. */
async function latestOf(name) {
  const url = `https://registry.npmjs.org/-/package/${name.replace("/", "%2f")}/dist-tags`;
  const response = await fetch(url, { headers: { "cache-control": "no-cache" } });
  if (response.status === 404) return undefined;
  if (!response.ok) fail(`${url} answered ${response.status}`);
  return (await response.json()).latest;
}

function distTag(version) {
  if (/^\d+\.\d+\.\d+$/.test(version)) return "latest";
  if (/-beta\.\d+$/.test(version)) return "beta";
  if (/-rc\.\d+$/.test(version)) return "next";
  return fail(`${version} is neither x.y.z, -beta.N nor -rc.N`);
}

const { values } = parseArgs({
  options: {
    publish: { type: "boolean", default: false },
    latest: { type: "boolean", default: false },
    dir: { type: "string" },
    otp: { type: "string" },
  },
});
if (values.otp !== undefined && !/^\d{6,8}$/.test(values.otp)) fail("--otp is a code of digits");

const head = run("git", ["rev-parse", "HEAD"]).trim();
const dir = values.dir ? resolve(values.dir) : download(head);
const { version, commit, packages } = JSON.parse(readFileSync(join(dir, "packages.json"), "utf8"));
if (commit !== head) fail(`the packages are from ${commit}, HEAD is ${head}`);
const tag = distTag(version);

console.log(`${version} from ${commit.slice(0, 7)}, under ${tag}`);
const waiting = [];
const conflicts = [];
for (const { name, file, integrity } of packages) {
  const digest = createHash("sha512")
    .update(readFileSync(join(dir, file)))
    .digest("base64");
  if (`sha512-${digest}` !== integrity) fail(`${file} is not the file packages.json names`);
  const there = await published(name, version);
  if (there === null) waiting.push({ name, file });
  else if (there !== integrity) conflicts.push(name);
  const state = there === null ? "to publish" : there === integrity ? "already on npm" : "DIFFERS";
  console.log(`  ${name}: ${state}`);
}
if (conflicts.length > 0) {
  fail(`${version} is on npm with other contents: ${conflicts.join(", ")}. Bump the version`);
}
function login() {
  const who = npm(["whoami"], { encoding: "utf8" });
  if (who.status !== 0) fail("not logged in to npm: run `npm login`");
  return who.stdout.trim();
}
if (values.latest) {
  // All or none: `create-lepton-app` at one version with a `cli` at another is what a
  // half-moved tag gives.
  if (waiting.length > 0) fail(`${waiting.length} packages of ${version} are not on npm yet`);
  const behind = [];
  for (const { name } of packages) {
    const now = await latestOf(name);
    if (now !== version) behind.push(name);
    console.log(`  latest of ${name}: ${now ?? "none"}${now === version ? "" : ` -> ${version}`}`);
  }
  if (behind.length === 0) {
    console.log(`latest is ${version} already`);
  } else if (!values.publish) {
    console.log("nothing changed; add --publish to point latest at it");
  } else {
    console.log(`as ${login()}`);
    for (const name of behind) {
      const args = ["dist-tag", "add", `${name}@${version}`, "latest"];
      if (values.otp) args.push(`--otp=${values.otp}`);
      if (npm(args, { stdio: "inherit" }).status !== 0) {
        fail(`latest of ${name} was not moved; run this again to continue from it`);
      }
    }
    console.log(`latest is ${version} for ${behind.length} packages`);
  }
} else if (waiting.length === 0) {
  console.log("nothing left to publish");
} else if (!values.publish) {
  console.log("nothing published; add --publish to publish them in this order");
} else {
  console.log(`publishing as ${login()}`);
  for (const { name, file } of waiting) {
    const args = ["publish", join(dir, file), "--tag", tag, "--access", "public"];
    if (values.otp) args.push(`--otp=${values.otp}`);
    // npm's own prompts (2FA in the browser) need the terminal.
    if (npm(args, { stdio: "inherit" }).status !== 0) {
      fail(`${name} was not published; run this again to continue from it`);
    }
  }
  console.log(`published ${waiting.length} packages of ${version} under ${tag}`);
}
