// Runs Gromit Reader's real frontend (the Vite dev server) in headless
// Chromium, which uses Blink as WebView2 does, with a stand-in for the Tauri
// backend. Use it to see and drive the reader without Windows (WebKitGTK can't
// load Hachidori, and paints nothing in a sandbox without a GPU).
//
//   invoke()     answered in the page from an in-memory store (window.__MOCK__)
//   open_book    returns what the real Rust parser produced for the book:
//                GROMIT_TEST_EPUB=book.epub cargo test parses_a_real_book -- --ignored --nocapture
//                prints it on the line starting BOOK_JSON (see reader-preview.mjs)
//   book files   served out of the EPUB by intercepting http://book.localhost/ over CDP
//
// It serves one book or several (see launch). Tauri events are never sent.
import { spawn } from "node:child_process";
import fs from "node:fs/promises";
import os from "node:os";
import path from "node:path";
import { readZip } from "../prepare-hachidori.mjs";

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const MIME = { xhtml: "application/xhtml+xml", html: "text/html", css: "text/css", jpg: "image/jpeg", jpeg: "image/jpeg", png: "image/png", gif: "image/gif", svg: "image/svg+xml" };

function backendScript(opened, initial) {
  return `(() => {
  const BOOKS = ${JSON.stringify(opened)};
  const store = Object.assign({ settings: {}, notes: [], nextId: 1, positions: [], log: [], vertical: null }, ${JSON.stringify(initial ?? {})});
  window.__MOCK__ = store;
  let cb = 1;
  window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener() {} };
  window.__TAURI_INTERNALS__ = {
    metadata: { currentWindow: { label: "main" }, currentWebview: { windowLabel: "main", label: "main" } },
    transformCallback(fn) { const id = cb++; window["_" + id] = fn; return id; },
    unregisterCallback(id) { delete window["_" + id]; },
    convertFileSrc: (p) => p,
    async invoke(cmd, args = {}) {
      switch (cmd) {
        case "list_books": return BOOKS.map((b) => b.book);
        case "open_book": {
          const BOOK = BOOKS.find((b) => b.book.id === args.id);
          if (!BOOK) throw "That book is no longer in the library.";
          const last = store.positions.filter((p) => p.bookId === args.id).at(-1);
          const book = { ...BOOK.book, ...(last ? { chapter: last.chapter, chapterChar: last.chapterChar, beforeChar: last.beforeChar, chapterProgress: last.chapterProgress, progress: last.progress } : {}) };
          if (store.vertical !== null) book.vertical = store.vertical;
          return { ...BOOK, book };
        }
        case "save_position": store.positions.push({ ...args.position, bookId: args.id }); return null;
        case "set_book_vertical": store.vertical = args.vertical; return null;
        case "list_notes": return store.notes.filter((n) => n.bookId === args.bookId);
        case "add_note": { const n = { ...args.note, id: store.nextId++, createdAt: Date.now(), updatedAt: Date.now() }; store.notes.push(n); return n; }
        case "update_note": { const n = store.notes.find((x) => x.id === args.id); n.text = args.text; return n; }
        case "delete_note": store.notes = store.notes.filter((n) => n.id !== args.id); return null;
        case "get_settings": return store.settings;
        case "set_setting": store.settings[args.key] = args.value; return null;
        case "take_launch_files": return [];
        case "log_page": store.log.push(args.page); return null;
        case "reading_log_path": return "C:\\\\Users\\\\you\\\\AppData\\\\Roaming\\\\Gromit Reader\\\\reading-log.sqlite";
        case "hachidori_info": return { supported: true, prepared: true, id: "bcokjcgaanenchhkiaeccbenkjnmoaba", version: "0.5.0", link: true, status: { state: "linked", detail: "127.0.0.1:8771", host: "Chrome" } };
        case "hachidori_start": return true;
        default: return null;
      }
    },
  };
})();`;
}

/**
 * Starts Chromium with the stand-in backend. Pass one book as { bookJson, epub }
 * or several as books: [{ bookJson, epub }]; each book's JSON can be changed
 * with edit(json, index) first (to show progress in the library, say).
 */
export async function launch({ bookJson, epub, books, width = 1280, height = 860, initial, edit }) {
  const list = books ?? [{ bookJson, epub }];
  const opened = [];
  const filesById = new Map();
  for (const [i, b] of list.entries()) {
    const json = JSON.parse(await fs.readFile(b.bookJson, "utf8"));
    edit?.(json, i);
    opened.push(json);
    filesById.set(json.book.id, readZip(await fs.readFile(b.epub)));
  }
  const profile = await fs.mkdtemp(path.join(os.tmpdir(), "gromit-chromium-"));
  const chrome = spawn("chromium", ["--headless=new", `--user-data-dir=${profile}`, "--remote-debugging-port=0", "--no-first-run", `--window-size=${width},${height}`, "about:blank"], { stdio: "ignore" });
  let port;
  for (let i = 0; i < 100 && !port; i++) {
    await sleep(100);
    port = (await fs.readFile(path.join(profile, "DevToolsActivePort"), "utf8").catch(() => "")).split("\n")[0];
  }
  const version = await (await fetch(`http://127.0.0.1:${port}/json/version`)).json();
  const ws = new WebSocket(version.webSocketDebuggerUrl);
  await new Promise((r) => ws.addEventListener("open", r, { once: true }));
  let nextId = 0;
  const pending = new Map();
  const consoleLines = [];
  let session;
  const send = (method, params = {}, sessionId = session) =>
    new Promise((resolve, reject) => {
      const id = ++nextId;
      pending.set(id, (m) => (m.error ? reject(new Error(`${method}: ${m.error.message}`)) : resolve(m.result)));
      ws.send(JSON.stringify({ id, method, params, ...(sessionId ? { sessionId } : {}) }));
    });
  ws.addEventListener("message", async (e) => {
    const msg = JSON.parse(e.data);
    if (msg.id && pending.has(msg.id)) {
      pending.get(msg.id)(msg);
      pending.delete(msg.id);
      return;
    }
    if (msg.method === "Fetch.requestPaused") {
      const { requestId, request } = msg.params;
      const [, bookId, inner] = decodeURIComponent(new URL(request.url).pathname).match(/^\/([^/]+)\/(.*)$/) ?? [];
      const bytes = inner ? filesById.get(bookId)?.get(inner) : undefined;
      const ext = (inner ?? "").split(".").pop().toLowerCase();
      send("Fetch.fulfillRequest", bytes
        ? { requestId, responseCode: 200, responseHeaders: [{ name: "Content-Type", value: MIME[ext] ?? "application/octet-stream" }, { name: "Access-Control-Allow-Origin", value: "*" }], body: bytes.toString("base64") }
        : { requestId, responseCode: 404, responseHeaders: [{ name: "Access-Control-Allow-Origin", value: "*" }], body: "" }).catch(() => {});
    } else if (msg.method === "Runtime.consoleAPICalled") {
      consoleLines.push(`${msg.params.type}: ${msg.params.args.map((a) => a.value ?? a.description).join(" ")}`);
    } else if (msg.method === "Runtime.exceptionThrown") {
      consoleLines.push(`exception: ${msg.params.exceptionDetails.exception?.description ?? msg.params.exceptionDetails.text}`);
    }
  });

  const { targetId } = await send("Target.createTarget", { url: "about:blank" }, null);
  session = (await send("Target.attachToTarget", { targetId, flatten: true }, null)).sessionId;
  await send("Page.enable");
  await send("Runtime.enable");
  await send("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: 1, mobile: false });
  await send("Emulation.setUserAgentOverride", { userAgent: "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/156.0.0.0 Safari/537.36 Edg/156.0.0.0" });
  await send("Fetch.enable", { patterns: [{ urlPattern: "http://book.localhost/*", requestStage: "Request" }] });
  await send("Page.addScriptToEvaluateOnNewDocument", { source: backendScript(opened, initial) });

  const page = {
    opened: opened[0],
    books: opened,
    console: consoleLines,
    send,
    async goto(url) {
      await send("Page.navigate", { url });
      await sleep(400);
    },
    async evaluate(expression) {
      const r = await send("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true });
      if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description ?? r.exceptionDetails.text);
      return r.result.value;
    },
    async waitFor(expression, timeout = 15000) {
      const end = Date.now() + timeout;
      while (Date.now() < end) {
        if (await page.evaluate(expression).catch(() => false)) return true;
        await sleep(150);
      }
      throw new Error(`timed out waiting for ${expression}`);
    },
    async key(key, { code = key, keyCode, modifiers = 0 } = {}) {
      const codes = { ArrowLeft: 37, ArrowUp: 38, ArrowRight: 39, ArrowDown: 40, PageDown: 34, PageUp: 33, Escape: 27, F11: 122, " ": 32, Enter: 13 };
      const vk = keyCode ?? codes[key] ?? key.toUpperCase().charCodeAt(0);
      await send("Input.dispatchKeyEvent", { type: "keyDown", key, code, windowsVirtualKeyCode: vk, modifiers });
      await send("Input.dispatchKeyEvent", { type: "keyUp", key, code, windowsVirtualKeyCode: vk, modifiers });
      await sleep(120);
    },
    async click(selector) {
      const box = await page.evaluate(`(() => { const r = document.querySelector(${JSON.stringify(selector)})?.getBoundingClientRect(); return r && { x: r.x + r.width / 2, y: r.y + r.height / 2 }; })()`);
      if (!box) throw new Error(`no ${selector}`);
      for (const type of ["mousePressed", "mouseReleased"]) await send("Input.dispatchMouseEvent", { type, x: box.x, y: box.y, button: "left", clickCount: 1 });
      await sleep(150);
    },
    async type(text) {
      await send("Input.insertText", { text });
    },
    async screenshot(file) {
      const { data } = await send("Page.captureScreenshot", { format: "png" });
      await fs.writeFile(file, Buffer.from(data, "base64"));
    },
    async resize(w, h) {
      await send("Emulation.setDeviceMetricsOverride", { width: w, height: h, deviceScaleFactor: 1, mobile: false });
      await sleep(500);
    },
    async close() {
      ws.close();
      chrome.kill();
      await sleep(300);
      await fs.rm(profile, { recursive: true, force: true });
    },
  };
  return page;
}
