// The ready-made permission prompt without a page: its words, its queue and what it keeps.
// The dialog itself is driven in real windows (`tools/ci/permission-page.ts`).
import assert from "node:assert/strict";
import { test } from "node:test";
import type { PermissionKind, PermissionRequest } from "../src/permission.ts";
import { decider, type PromptOptions, type PromptText, promptText } from "../src/prompt.ts";

const page = { app: "Notes", origin: "http://lepton.localhost", language: "en-GB" };

test("the app is named, or the other site that asks", () => {
  const own = promptText({ kinds: ["camera", "microphone"], origin: page.origin }, page);
  assert.deepEqual(own, {
    title: "Notes is asking for permission",
    body: "Use the camera\nUse the microphone",
    allow: "Allow",
    deny: "Don't allow",
    lang: "en",
  });
  const unknown = promptText({ kinds: ["geolocation"] }, { ...page, language: "tr-TR" });
  assert.equal(unknown.title, "Notes izin istiyor");
  assert.equal(unknown.body, "Konumunu bilmek");
  assert.equal(unknown.lang, "tr");
  const foreign = promptText({ kinds: ["camera"], origin: "https://maps.example" }, page);
  assert.equal(foreign.title, "https://maps.example is asking for permission");
  assert.equal(
    promptText({ kinds: ["xr"] }, { ...page, app: "" }).title,
    "This app is asking for permission",
  );
});

interface Shown {
  readonly title: string;
  readonly answer: (allow: boolean) => void;
}

function setup(options: PromptOptions = {}) {
  const shown: Shown[] = [];
  const decide = decider(
    options,
    (text, signal) =>
      new Promise((resolve) => {
        shown.push({ title: text.title, answer: resolve });
        signal.addEventListener("abort", () => resolve(false));
      }),
    ({ id }): PromptText => ({ title: String(id), body: "", allow: "", deny: "" }),
  );
  return { shown, decide };
}

function request(id: number, kind: PermissionKind, signal = new AbortController().signal) {
  return { id, kinds: [kind], signal } satisfies PermissionRequest;
}

const settle = () => new Promise((wake) => setImmediate(wake));
const titles = (shown: readonly Shown[]) => shown.map(({ title }) => title);

test("one prompt at a time; one that ran out while waiting is never shown", async () => {
  const { shown, decide } = setup();
  const second = new AbortController();
  const answers = [
    decide(request(1, "camera")),
    decide(request(2, "geolocation", second.signal)),
    decide(request(3, "notifications")),
  ];
  await settle();
  assert.deepEqual(titles(shown), ["1"]);
  second.abort();
  shown[0]?.answer(true);
  await settle();
  assert.deepEqual(titles(shown), ["1", "3"]);
  shown[1]?.answer(false);
  assert.deepEqual(await Promise.all(answers), [true, false, false]);
});

test("answers are asked again unless `remember`, and running out is not an answer", async () => {
  const forgetful = setup();
  void forgetful.decide(request(1, "camera"));
  await settle();
  forgetful.shown[0]?.answer(true);
  void forgetful.decide(request(2, "camera"));
  await settle();
  assert.deepEqual(titles(forgetful.shown), ["1", "2"]);

  const { shown, decide } = setup({ remember: true });
  const late = new AbortController();
  const first = decide(request(1, "camera", late.signal));
  await settle();
  late.abort();
  assert.equal(await first, false);
  const again = decide(request(2, "camera"));
  await settle();
  shown[1]?.answer(true);
  assert.equal(await again, true);
  assert.equal(await decide(request(3, "camera")), true);
  void decide(request(4, "microphone"));
  await settle();
  assert.deepEqual(titles(shown), ["1", "2", "4"]);
});

test("a prompt that throws does not stop the next", async () => {
  let calls = 0;
  const decide = decider(
    {},
    () => {
      calls += 1;
      return calls === 1 ? Promise.reject(new Error("no page")) : Promise.resolve(true);
    },
    () => ({ title: "", body: "", allow: "", deny: "" }),
  );
  const [first, second] = await Promise.allSettled([
    decide(request(1, "camera")),
    decide(request(2, "camera")),
  ]);
  assert.equal(first?.status, "rejected");
  assert.deepEqual(second, { status: "fulfilled", value: true });
});
