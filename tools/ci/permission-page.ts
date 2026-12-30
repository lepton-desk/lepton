// The page of the permission check (`wpe` and `windows` workflows): what `"ask"` in
// `webPermissions` and the ready-made prompt do in a real window. The title says what the
// page waits for (`PERM-WAIT click`, `PERM-WAIT prompt <kinds>`), how far it got before the
// first question (`PERM-STEP <step>`: the last one is where it stopped), and at the end:
//   PERM notifications=<answer> clicked=<whether it took a click> asked=<kinds>@<origin>
//        state=<Notification.permission> geolocation=<error code> after=<seconds>
//        expired=<whether the signal aborted> prompts=<dialogs seen open> left=<still there>
// The script allows notifications with Tab and Enter ("Don't allow" has the focus) and
// never answers geolocation, so the core denies it after a minute and the prompt goes.
import { onPermissionRequest, permissionPrompt } from "@lepton-desk/api/permission";

const step = (name: string) => {
  document.title = `PERM-STEP ${name}`;
};
step("script");

// A strict policy: the prompt's style must not need an exception.
const policy = document.createElement("meta");
policy.httpEquiv = "Content-Security-Policy";
policy.content = "style-src 'none'";
document.head.append(policy);

const failures: string[] = [];
const failed = (what: string) => {
  failures.push(what);
  if (document.title.startsWith("PERM-STEP")) step(`failed: ${what}`);
};
addEventListener("unhandledrejection", (event) => failed(String(event.reason)));
addEventListener("error", (event) => failed(event.message));

const open = () => document.querySelectorAll("[data-lepton-permission]").length;
const seen: string[] = [];
let prompts = 0;
let expired = false;
const prompt = permissionPrompt();

await onPermissionRequest((request) => {
  seen.push(`${request.kinds.join("+")}@${request.origin ?? "unknown"}`);
  request.signal.addEventListener("abort", () => {
    expired = true;
  });
  const answer = prompt(request);
  setTimeout(() => {
    prompts += open();
    document.title = `PERM-WAIT prompt ${request.kinds.join("+")}`;
  }, 300);
  return answer;
});

step(`asking, state=${Notification.permission} isolated=${crossOriginIsolated}`);
let answer = await Notification.requestPermission();
let clicked = false;
if (seen.length === 0) {
  // The engine refused without asking: WebKit wants a click first. wpe-window.sh gives one.
  document.title = `PERM-WAIT click (notifications=${answer})`;
  await new Promise((resolve) => addEventListener("click", resolve, { once: true }));
  answer = await Notification.requestPermission();
  clicked = true;
}
const state = Notification.permission;
const started = performance.now();
const code = await new Promise<number>((resolve) => {
  navigator.geolocation.getCurrentPosition(
    () => resolve(0),
    (error) => resolve(error.code),
  );
});
const after = Math.round((performance.now() - started) / 1000);
// The late answer comes back refused; it must not surface.
await new Promise((resolve) => setTimeout(resolve, 1000));
document.title = [
  `PERM notifications=${answer}`,
  `clicked=${clicked}`,
  `asked=${seen.join(",")}`,
  `state=${state}`,
  `geolocation=${code}`,
  `after=${after}`,
  `expired=${expired}`,
  `prompts=${prompts}`,
  `left=${open()}`,
  `unhandled=${failures.length === 0 ? "none" : failures.join(";")}`,
].join(" ");
