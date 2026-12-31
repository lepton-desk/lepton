// Generated from `wasm/wasm.ts` by tools/transpile-assets.mjs.
//
// Edit the TypeScript source, not this file: this one is rewritten on every run and
// an edit made here is lost without warning. Running the script in check mode is what
// keeps the two in step.

/**
 * The page's WebAssembly module: `src-wasm/main.zig`, compiled to `public/page.wasm` by
 * `lepton build` and `lepton dev`.
 *
 * Add an exported function there, its type to `PageModule`, and a function here that calls it.
 */
let page = null;
/** Resolves once the module can be called; rejects when it could not be loaded. */
export const ready = WebAssembly.instantiateStreaming(fetch("/page.wasm")).then(({ instance }) => {
  page = instance.exports;
});
ready.catch((error) => {
  console.error("page.wasm could not be loaded:", error);
});
/** How full the ring is, as a percentage; a dash until the module is there. */
export function ringUsed(free, capacity) {
  if (page === null) {
    return "–";
  }
  return `${page.ringUsedPermille(free, capacity) / 10} %`;
}
