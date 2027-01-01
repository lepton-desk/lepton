// The page of the WPE check (`wpe` workflow, wpe-window.sh). It names what it saw in the
// window's title, which the script reads from the compositor:
// - `ci ready runs=<n> …` once the core answered, frames were drawn and the storage was
//   read; `ci failed <what>` instead when one of those did not work;
// - `ci typed <text>`, `ci click`, `ci size <w>x<h>`, `ci opened <link>` for what the
//   script then does to the window from outside;
// - `ci keep <word>` once `leptonci://keep/<word>` was entrusted to the core, which
//   `ci ready` then names as `kept=<word>` when the page was opened again.
import { info, keep, kept, onOpened } from "@lepton-desk/api/app";
import { onResized, state } from "@lepton-desk/api/window";

// One flat colour under everything: the script looks for it in the screenshot.
document.documentElement.style.background = "#0a84ff";
document.body.style.cssText = "margin:0;background:#0a84ff;color:#fff;font:16px sans-serif";

const input = document.createElement("input");
input.style.cssText = "position:fixed;left:20px;top:20px;width:300px;height:32px";
input.addEventListener("input", () => {
  document.title = `ci typed ${input.value}`;
});
const button = document.createElement("button");
button.textContent = "Click";
button.style.cssText = "position:fixed;left:20px;top:80px;width:160px;height:60px";
button.addEventListener("click", () => {
  document.title = "ci click";
});
document.body.append(input, button);

async function framesInOneSecond(): Promise<number> {
  const until = performance.now() + 1000;
  let frames = 0;
  while (performance.now() < until) {
    await new Promise((resolve) => requestAnimationFrame(resolve));
    frames += 1;
  }
  return frames;
}

function webgl(): string {
  for (const kind of ["webgl2", "webgl"]) {
    if (document.createElement("canvas").getContext(kind)) return kind;
  }
  return "none";
}

async function check(): Promise<string> {
  const app = info();
  if (app.name === "" || app.identifier === "") throw new Error("info() is empty");
  // A round trip to the core over the binary transport.
  await state();
  const runs = Number(localStorage.getItem("runs") ?? "0") + 1;
  localStorage.setItem("runs", String(runs));
  await onResized(({ width, height }) => {
    document.title = `ci size ${width}x${height}`;
  });
  const word = await kept<string>();
  await onOpened((args) => {
    const keeps = args.map((arg) => /^leptonci:\/\/keep\/([a-z]+)/.exec(arg)?.[1]).find(Boolean);
    if (keeps !== undefined) {
      void keep(keeps).then(() => {
        document.title = `ci keep ${keeps}`;
      });
      return;
    }
    document.title = `ci opened ${args.find((arg) => arg.includes("://")) ?? "nothing"}`;
  });
  const frames = await framesInOneSecond();
  if (frames < 5) throw new Error(`${frames} frames in a second`);
  input.focus();
  return `runs=${runs} kept=${word ?? "nothing"} frames=${frames} webgl=${webgl()} app=${app.identifier}`;
}

check().then(
  (seen) => {
    document.title = `ci ready ${seen}`;
  },
  (error: unknown) => {
    document.title = `ci failed ${error instanceof Error ? error.message : String(error)}`;
  },
);
