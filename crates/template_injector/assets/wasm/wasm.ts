/**
 * The page's WebAssembly module: `src-wasm/main.zig`, compiled to `public/page.wasm` by
 * `lepton build` and `lepton dev`.
 *
 * Add an exported function there, its type to `PageModule`, and a function here that calls it.
 */

/** What `src-wasm/main.zig` exports. */
interface PageModule {
  readonly ringUsedPermille: (free: number, capacity: number) => number;
}

let page: PageModule | null = null;

/** Resolves once the module can be called; rejects when it could not be loaded. */
export const ready: Promise<void> = WebAssembly.instantiateStreaming(fetch("/page.wasm")).then(
  ({ instance }) => {
    page = instance.exports as unknown as PageModule;
  },
);

ready.catch((error: unknown) => {
  console.error("page.wasm could not be loaded:", error);
});

/** How full the ring is, as a percentage; a dash until the module is there. */
export function ringUsed(free: number, capacity: number): string {
  if (page === null) {
    return "–";
  }
  return `${page.ringUsedPermille(free, capacity) / 10} %`;
}
