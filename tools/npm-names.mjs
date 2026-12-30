// Reading a package from npm without installing it: `migrate-names*.mjs` compare the names
// it exports. In memory, checked against npm's integrity, never run.
import { createHash } from "node:crypto";
import { gunzipSync } from "node:zlib";

export const REGISTRY = "https://registry.npmjs.org";

/** `url`'s answer, asked three times; a status in `accepted` is an answer too. */
export async function get(url, accepted = []) {
  for (let attempt = 1; ; attempt += 1) {
    try {
      const answer = await fetch(url, { signal: AbortSignal.timeout(20_000) });
      if (answer.ok || accepted.includes(answer.status)) return answer;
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
export function exported(where, source) {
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

/** The files of one version, `about` being the registry's own document. */
export async function packed(name, about, version) {
  const { dist } = about.versions[version];
  const bytes = Buffer.from(await (await get(dist.tarball)).arrayBuffer());
  const integrity = `sha512-${createHash("sha512").update(bytes).digest("base64")}`;
  if (integrity !== dist.integrity) throw new Error(`${name}@${version} is not what npm lists`);
  return files(gunzipSync(bytes));
}
