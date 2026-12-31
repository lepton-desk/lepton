import { defineConfig } from "vite";
import lepton from "./lepton.config.json" with { type: "json" };

// `wasm.threads` in lepton.config.json: under `lepton dev` the page is cross-origin
// isolated, as the core makes it in a built app, so WebAssembly threads work in both.
const config: { identifier: string; wasm?: { threads?: boolean; source?: string } } = lepton;
const isolation = {
  "Cross-Origin-Opener-Policy": "same-origin",
  "Cross-Origin-Embedder-Policy": "require-corp",
};

// `npm create vite` writes none for Lit; this one only gives the dev server its headers.
export default defineConfig({
  server: { headers: config.wasm?.threads ? isolation : {} },
});
