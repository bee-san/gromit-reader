// Runs Gromit Reader's real frontend (the Vite dev server) in headless
// Chromium, which uses Blink as WebView2 does, against the real backend: the
// dev server (src-tauri/src/devserver.rs) answers every data request with the
// same Rust code the app runs, on a throwaway data folder. Use it to see and
// drive the UI without Windows (WebKitGTK can't load Hachidori, and paints
// nothing in a sandbox without a GPU).
//
//   invoke("call")      POSTed to the dev server
//   book files          http://book.localhost/… requests, fetched from the dev server over CDP
//   window commands     (Hachidori) answered in the page: Hachidori shows as linked
import { spawn, spawnSync } from "node:child_process";
import fs from "node:fs/promises";
import net from "node:net";
import os from "node:os";
import path from "node:path";

const root = path.resolve(import.meta.dirname, "..", "..");
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

function freePort() {
  return new Promise((resolve) => {
    const server = net.createServer();
    server.listen(0, "127.0.0.1", () => {
      const { port } = server.address();
      server.close(() => resolve(port));
    });
  });
}

function pageScript(port, hachidori) {
  return `(() => {
  // Anything the app's Content-Security-Policy blocks (see serve-build.mjs).
  document.addEventListener("securitypolicyviolation", (e) => console.error("CSP blocked " + e.violatedDirective + ": " + (e.blockedURI || "inline") + " at " + e.sourceFile + ":" + e.lineNumber));
  let cb = 1;
  window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener() {} };
  window.__TAURI_INTERNALS__ = {
    metadata: { currentWindow: { label: "main" }, currentWebview: { windowLabel: "main", label: "main" } },
    transformCallback(fn) { const id = cb++; window["_" + id] = fn; return id; },
    unregisterCallback(id) { delete window["_" + id]; },
    convertFileSrc: (p) => p,
    async invoke(cmd, args = {}) {
      if (cmd === "call") {
        const r = await fetch("http://127.0.0.1:${port}/call", { method: "POST", body: JSON.stringify(args) });
        const v = await r.json();
        if ("error" in v) throw v.error;
        return v.ok;
      }
      switch (cmd) {
        case "hachidori_info": return ${JSON.stringify(hachidori)};
        case "hachidori_start": return true;
        case "export_text": window.__exported = args; return true;
        // Events: page.emit() calls the handler a page registered.
        case "plugin:event|listen": (window.__listeners ??= {})[args.event] = args.handler; return args.handler;
        case "relay_status": return "Running";
        case "plugin:app|version": return "0.1.0";
        case "plugin:updater|check": return null;
        default: return null;
      }
    },
  };
})();`;
}

/**
 * Starts the dev server on a fresh data folder (or `dataDir`), imports `books`
 * (file paths), and opens Chromium on it. `page.call(cmd, args)` reaches the
 * backend directly, to set things up or check them.
 */
export async function launch({ books = [], width = 1280, height = 860, dataDir, hachidori } = {}) {
  const build = spawnSync("cargo", ["build", "--quiet", "--features", "devserver", "--bin", "gromit-devserver"], {
    cwd: path.join(root, "src-tauri"),
    encoding: "utf8",
  });
  if (build.status !== 0) throw new Error(`building the dev server failed:\n${build.stderr}`);
  const data = dataDir ?? (await fs.mkdtemp(path.join(os.tmpdir(), "gromit-data-")));
  const port = await freePort();
  const server = spawn(path.join(root, "src-tauri", "target", "debug", "gromit-devserver"), [data, String(port)], { stdio: "ignore" });
  const base = `http://127.0.0.1:${port}`;
  for (let i = 0; i < 100; i++) {
    if (await fetch(`${base}/call`, { method: "POST", body: "{}" }).then(() => true, () => false)) break;
    await sleep(100);
  }
  const call = async (cmd, args = {}) => {
    const v = await (await fetch(`${base}/call`, { method: "POST", body: JSON.stringify({ cmd, args }) })).json();
    if ("error" in v) throw new Error(`${cmd}: ${v.error}`);
    return v.ok;
  };
  if (books.length) {
    const outcome = await call("import_books", { paths: books.map((b) => path.resolve(b)) });
    if (outcome.errors.length) throw new Error(outcome.errors.join("\n"));
  }

  const profile = await fs.mkdtemp(path.join(os.tmpdir(), "gromit-chromium-"));
  const chrome = spawn("chromium", ["--headless=new", `--user-data-dir=${profile}`, "--remote-debugging-port=0", "--no-first-run", `--window-size=${width},${height}`, "about:blank"], { stdio: "ignore" });
  let devtools;
  for (let i = 0; i < 100 && !devtools; i++) {
    await sleep(100);
    devtools = (await fs.readFile(path.join(profile, "DevToolsActivePort"), "utf8").catch(() => "")).split("\n")[0];
  }
  const version = await (await fetch(`http://127.0.0.1:${devtools}/json/version`)).json();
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
      const range = Object.entries(request.headers).find(([k]) => k.toLowerCase() === "range")?.[1];
      const r = await fetch(`${base}/book${new URL(request.url).pathname}`, range ? { headers: { Range: range } } : {}).catch(() => null);
      const body = r ? Buffer.from(await r.arrayBuffer()) : Buffer.alloc(0);
      send("Fetch.fulfillRequest", {
        requestId,
        responseCode: r?.status ?? 502,
        responseHeaders: [
          { name: "Content-Type", value: r?.headers.get("content-type") ?? "text/plain" },
          { name: "Access-Control-Allow-Origin", value: "*" },
          { name: "Access-Control-Expose-Headers", value: "Content-Range" },
          ...(r?.headers.get("content-range") ? [{ name: "Content-Range", value: r.headers.get("content-range") }] : []),
        ],
        body: body.toString("base64"),
      }).catch(() => {});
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
  await send("Page.addScriptToEvaluateOnNewDocument", {
    source: pageScript(port, hachidori ?? { supported: true, prepared: true, id: "bcokjcgaanenchhkiaeccbenkjnmoaba", version: "0.5.0", link: true, status: { state: "linked", detail: "127.0.0.1:8771", host: "Chrome" } }),
  });

  const page = {
    call,
    dataDir: data,
    books: await call("list_books"),
    console: consoleLines,
    send,
    /** Sends a Tauri event (such as "open-files") to the handler the page registered for it. */
    async emit(event, payload) {
      return page.evaluate(`(() => { const id = window.__listeners?.[${JSON.stringify(event)}]; if (id) window["_" + id]({ event: ${JSON.stringify(event)}, id: 0, payload: ${JSON.stringify(payload)} }); return !!id; })()`);
    },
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
      await page.clickAt(box.x, box.y);
    },
    async clickAt(x, y) {
      for (const type of ["mousePressed", "mouseReleased"]) await send("Input.dispatchMouseEvent", { type, x, y, button: "left", clickCount: 1 });
      await sleep(150);
    },
    async drag(from, to) {
      await send("Input.dispatchMouseEvent", { type: "mousePressed", x: from.x, y: from.y, button: "left", clickCount: 1 });
      for (let i = 1; i <= 8; i++) {
        await send("Input.dispatchMouseEvent", { type: "mouseMoved", x: from.x + ((to.x - from.x) * i) / 8, y: from.y + ((to.y - from.y) * i) / 8, button: "left", buttons: 1 });
      }
      await send("Input.dispatchMouseEvent", { type: "mouseReleased", x: to.x, y: to.y, button: "left", clickCount: 1 });
      await sleep(200);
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
      server.kill();
      await sleep(300);
      await fs.rm(profile, { recursive: true, force: true });
      if (!dataDir) await fs.rm(data, { recursive: true, force: true });
    },
  };
  return page;
}
