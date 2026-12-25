// The page of the permission check (`wpe` and `windows` workflows): what `"ask"` in
// `webPermissions` does in a real window. The result goes into the window's title:
//   PERM notifications=<answer> clicked=<whether it took a click> asked=<kinds>@<origin> state=<Notification.permission>
//        geolocation=<error code> expired=<whether the signal aborted> after=<seconds>
// Notifications are allowed by the handler; geolocation is never answered, so the core
// denies it after a minute (error code 1) and says so.
import { onPermissionRequest } from "@lepton-desk/api/permission";

const seen: string[] = [];
let expired = false;

await onPermissionRequest(({ kinds, origin, signal }) => {
  seen.push(`${kinds.join("+")}@${origin ?? "unknown"}`);
  if (kinds.includes("notifications")) return true;
  return new Promise<boolean>((resolve) => {
    signal.addEventListener("abort", () => {
      expired = true;
      // Too late on purpose: the core has already denied it.
      resolve(true);
    });
  });
});

const failures: string[] = [];
addEventListener("unhandledrejection", (event) => failures.push(String(event.reason)));

document.title = "PERM-WAIT notifications";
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
document.title = `PERM-WAIT geolocation (notifications=${answer})`;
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
  `expired=${expired}`,
  `after=${after}`,
  `unhandled=${failures.length === 0 ? "none" : failures.join(";")}`,
].join(" ");
