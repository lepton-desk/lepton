/**
 * The ready-made prompt of `@lepton-desk/api/permission`: its words, its queue, and the
 * dialog it draws in the page. Not an entry point: `permission.ts` exports `permissionPrompt`.
 *
 * Drawn by the page, not the system: the page answers the request anyway, and one dialog
 * behaves the same on WPE WebKit and WebView2 (`docs/permission-prompt.md`).
 *
 * @module
 */

import { info } from "./app.ts";
import type { PermissionKind, PermissionRequest } from "./permission.ts";

/** What the prompt says. */
export interface PromptText {
  readonly title: string;
  /** Line breaks are kept. */
  readonly body: string;
  readonly allow: string;
  readonly deny: string;
  /** The language of the words, for screen readers: `"de"`. The page's own when absent. */
  readonly lang?: string;
}

export interface PromptOptions {
  /**
   * Keep an answer for the same kinds and origin until the page is loaded again, instead of
   * asking each time. Off by default.
   */
  readonly remember?: boolean;
  /** Your own words, instead of the prompt's English or Turkish. */
  readonly text?: (request: PermissionRequest) => PromptText;
}

/** Shows `text` and resolves with the answer; `false` once `signal` aborts. */
export type Show = (text: PromptText, signal: AbortSignal) => Promise<boolean>;

const words = {
  en: {
    lang: "en",
    title: (who: string) => `${who} is asking for permission`,
    someone: "This app",
    allow: "Allow",
    deny: "Don't allow",
    kinds: {
      notifications: "Show notifications",
      camera: "Use the camera",
      microphone: "Use the microphone",
      geolocation: "Know your location",
      "pointer-lock": "Hide and capture the mouse pointer",
      "device-info": "See the names of your cameras and microphones",
      "media-keys": "Play protected media",
      "storage-access": "Use its own cookies and data in this window",
      xr: "Use virtual reality devices",
    } satisfies Record<PermissionKind, string>,
  },
  tr: {
    lang: "tr",
    title: (who: string) => `${who} izin istiyor`,
    someone: "Bu uygulama",
    allow: "İzin ver",
    deny: "İzin verme",
    kinds: {
      notifications: "Bildirim göstermek",
      camera: "Kamerayı kullanmak",
      microphone: "Mikrofonu kullanmak",
      geolocation: "Konumunu bilmek",
      "pointer-lock": "Fare imlecini gizleyip yakalamak",
      "device-info": "Kameralarının ve mikrofonlarının adlarını görmek",
      "media-keys": "Korumalı medya oynatmak",
      "storage-access": "Bu pencerede kendi çerezlerini ve verilerini kullanmak",
      xr: "Sanal gerçeklik aygıtlarını kullanmak",
    } satisfies Record<PermissionKind, string>,
  },
};

/** The prompt's own words. Another origin than the page's own is named; else the app is. */
export function promptText(
  request: Pick<PermissionRequest, "kinds" | "origin">,
  page: { readonly app: string; readonly origin: string; readonly language: string },
): PromptText {
  const said = /^tr\b/i.test(page.language) ? words.tr : words.en;
  const foreign = request.origin !== undefined && request.origin !== page.origin;
  const who = foreign ? request.origin : page.app;
  return {
    title: said.title(who || said.someone),
    body: request.kinds.map((kind) => said.kinds[kind] ?? kind).join("\n"),
    allow: said.allow,
    deny: said.deny,
    lang: said.lang,
  };
}

/** A handler for `onPermissionRequest` that shows one prompt at a time. */
export function decider(
  options: PromptOptions,
  show: Show,
  textOf: (request: PermissionRequest) => PromptText,
): (request: PermissionRequest) => Promise<boolean> {
  const answers = new Map<string, boolean>();
  let last: Promise<unknown> = Promise.resolve();
  const ask = async (request: PermissionRequest): Promise<boolean> => {
    // Its minute ran out while it waited for the prompt before it.
    if (request.signal.aborted) return false;
    const key = `${[...request.kinds].sort().join(",")} ${request.origin ?? ""}`;
    const known = answers.get(key);
    if (known !== undefined) return known;
    const allow = await show(textOf(request), request.signal);
    // Running out of time is not an answer to keep.
    if (options.remember === true && !request.signal.aborted) answers.set(key, allow);
    return allow;
  };
  return (request) => {
    const answer = last.then(() => ask(request));
    last = answer.catch(() => undefined);
    return answer;
  };
}

/** What the page is: its application, address and language. */
export function pageText(request: PermissionRequest): PromptText {
  let app = "";
  try {
    app = info().name;
  } catch {
    // A core from before `info()`: "This app".
  }
  return promptText(request, { app, origin: location.origin, language: navigator.language });
}

const css = `
:host { all: initial !important; }
dialog {
  color-scheme: light dark;
  box-sizing: border-box;
  width: min(400px, calc(100vw - 32px));
  max-height: calc(100vh - 32px);
  overflow: auto;
  padding: 20px;
  border: 1px solid light-dark(#d0d0d0, #4a4a4a);
  border-radius: 10px;
  background: light-dark(#ffffff, #2a2a2a);
  color: light-dark(#1a1a1a, #f2f2f2);
  font: 14px/1.5 system-ui, sans-serif;
  box-shadow: 0 12px 40px rgb(0 0 0 / 0.35);
}
dialog::backdrop { background: rgb(0 0 0 / 0.4); }
h2 { margin: 0 0 8px; font-size: 16px; line-height: 1.35; overflow-wrap: anywhere; }
p { margin: 0 0 20px; white-space: pre-line; overflow-wrap: anywhere; }
div { display: flex; flex-wrap: wrap; justify-content: flex-end; gap: 8px; }
button {
  min-height: 34px;
  padding: 6px 16px;
  border: 1px solid light-dark(#8a8a8a, #8a8a8a);
  border-radius: 6px;
  background: light-dark(#f5f5f5, #3a3a3a);
  color: inherit;
  font: inherit;
}
button:hover { background: light-dark(#e6e6e6, #4a4a4a); }
button:focus-visible { outline: 2px solid light-dark(#0a5bd3, #7ab4ff); outline-offset: 2px; }
`;

/**
 * The dialog, in a closed shadow root so that neither the application's styles nor its own
 * reach the other (`:host` undoes what is inherited, or would hide every `div`); by a constructed sheet, which a page's CSP does not refuse as it does a
 * `style` element. "Don't allow" has the focus and Esc denies: Enter alone grants nothing.
 */
export function showDialog(text: PromptText, signal: AbortSignal): Promise<boolean> {
  const host = document.createElement("div");
  host.dataset.leptonPermission = "";
  if (text.lang !== undefined) host.lang = text.lang;
  const root = host.attachShadow({ mode: "closed" });
  const sheet = new CSSStyleSheet();
  sheet.replaceSync(css);
  root.adoptedStyleSheets = [sheet];

  const dialog = document.createElement("dialog");
  dialog.setAttribute("role", "alertdialog");
  // By its own words, not the page's direction.
  dialog.dir = "auto";
  dialog.setAttribute("aria-labelledby", "title");
  dialog.setAttribute("aria-describedby", "body");
  const title = document.createElement("h2");
  title.id = "title";
  title.textContent = text.title;
  const body = document.createElement("p");
  body.id = "body";
  body.textContent = text.body;
  const buttons = document.createElement("div");
  const deny = document.createElement("button");
  deny.type = "button";
  deny.textContent = text.deny;
  const allow = document.createElement("button");
  allow.type = "button";
  allow.textContent = text.allow;
  buttons.append(deny, allow);
  dialog.append(title, body, buttons);
  root.append(dialog);
  // Beside the body: an application that draws its body anew leaves the prompt alone.
  document.documentElement.append(host);

  return new Promise((resolve) => {
    const finish = (allowed: boolean): void => {
      signal.removeEventListener("abort", expire);
      dialog.close();
      host.remove();
      resolve(allowed);
    };
    const expire = (): void => finish(false);
    signal.addEventListener("abort", expire);
    deny.addEventListener("click", () => finish(false));
    allow.addEventListener("click", () => finish(true));
    // Esc, or whatever else closes it. After `finish` this resolves nothing again.
    dialog.addEventListener("close", () => finish(false), { once: true });
    // Its keys are not the application's shortcuts.
    for (const type of ["keydown", "keyup"]) {
      dialog.addEventListener(type, (event) => event.stopPropagation());
    }
    dialog.showModal();
    deny.focus();
  });
}
