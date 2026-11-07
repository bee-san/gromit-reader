#!/usr/bin/env node
// Windows end-to-end check of an installed Gromit Reader (run by
// .github/workflows/windows-e2e.yml on a GitHub Windows runner, after the
// installer has run). It starts the app with WebView2's debugging port open
// and checks, through it and through the app's own commands:
//
//   the installer's file associations · the app opening a book passed on its
//   command line · vertical text rendering · Hachidori loaded into WebView2
//   (its engine page, its content script in the reader) · Gromit's relay, and
//   Gromit's Hachidori linking through it to a stand-in sharing browser ·
//   Claude Code found through npm's claude.cmd · manga OCR (model download and
//   a read page) · the mokuro.moe catalog · the window title Tidepool sees.
//
// Screenshots and report.json go to --out. Exits 1 if a required check fails.
//
//   node scripts/e2e/windows-smoke.mjs --out e2e-out

import { execFileSync, spawn } from "node:child_process";
import crypto from "node:crypto";
import fs from "node:fs";
import net from "node:net";
import os from "node:os";
import path from "node:path";
import { parseArgs } from "node:util";

const { values } = parseArgs({ options: { out: { type: "string", default: "e2e-out" }, exe: { type: "string" } } });
const root = path.resolve(import.meta.dirname, "..", "..");
const out = path.resolve(values.out);
fs.mkdirSync(out, { recursive: true });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const HACHIDORI_ID = "bcokjcgaanenchhkiaeccbenkjnmoaba";
const PORT = 9222;

const checks = [];
const report = { checks };
/** Written after every check, so a run that's cut short still leaves its findings. */
const save = () => fs.writeFileSync(path.join(out, "report.json"), JSON.stringify(report, null, 2));
function check(name, ok, detail, required = true) {
  checks.push({ name, ok: !!ok, required, detail });
  console.log(`${ok ? "PASS" : required ? "FAIL" : "WARN"}  ${name}${detail === undefined ? "" : `: ${typeof detail === "string" ? detail : JSON.stringify(detail)}`}`);
  save();
}
/** Gives up on `promise` after `ms`, so one stuck call can't hang the run. */
function timeout(promise, ms, what) {
  let timer;
  return Promise.race([promise, new Promise((_, reject) => (timer = setTimeout(() => reject(new Error(`${what} took over ${ms / 1000} s`)), ms)))]).finally(() => clearTimeout(timer));
}
// The whole run gets 15 minutes.
setTimeout(() => {
  check("run finished in time", false, "stopped after 15 minutes");
  try {
    execFileSync("taskkill", ["/IM", "gromit-reader.exe", "/T", "/F"], { stdio: "ignore" });
  } catch {}
  process.exit(1);
}, 15 * 60_000).unref();
async function until(fn, ms, every = 500) {
  const end = Date.now() + ms;
  let last;
  while (Date.now() < end) {
    try {
      last = await fn();
      if (last) return last;
    } catch (e) {
      last = e;
    }
    await sleep(every);
  }
  return last instanceof Error ? undefined : last;
}

// ---- The installed app ---------------------------------------------------------

const installDir = path.join(process.env.LOCALAPPDATA ?? "", "Gromit Reader");
const exe =
  values.exe ??
  (fs.existsSync(installDir) ? fs.readdirSync(installDir) : [])
    .filter((f) => f.toLowerCase().endsWith(".exe") && !/^uninstall/i.test(f))
    .map((f) => path.join(installDir, f))[0];
check("installed", exe && fs.existsSync(exe), exe ?? `nothing in ${installDir}`);
if (!exe) process.exit(1);
check("Hachidori bundled", fs.existsSync(path.join(path.dirname(exe), "extensions", "hachidori", "manifest.json")), path.join(path.dirname(exe), "extensions"));

const reg = (key) => {
  try {
    return execFileSync("reg", ["query", key], { encoding: "utf8" }).trim().split(/\r?\n/).slice(0, 4).join(" | ");
  } catch {
    return null;
  }
};
for (const ext of [".epub", ".cbz", ".mokuro"]) {
  const value = reg(`HKCU\\Software\\Classes\\${ext}`) ?? reg(`HKLM\\Software\\Classes\\${ext}`);
  check(`file association ${ext}`, value, value ?? "not registered", false);
}

const data = fs.mkdtempSync(path.join(os.tmpdir(), "gromit-e2e-"));
const epub = path.join(root, "tests", "fixtures", "rashomon.epub");
const cbz = path.join(root, "tests", "fixtures", "sample-manga.cbz");
const app = spawn(exe, [epub], {
  env: { ...process.env, GROMIT_DATA_DIR: data, WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${PORT}` },
  stdio: "ignore",
});
let exited = null;
app.on("exit", (code, signal) => (exited = { code, signal }));
const ps = (command) => {
  try {
    return execFileSync("powershell", ["-NoProfile", "-Command", command], { encoding: "utf8", timeout: 30_000 }).trim();
  } catch (e) {
    return String(e.stdout || e);
  }
};
/** What's going on when the app doesn't answer: its processes, WebView2's, and the screen. */
function diagnose() {
  const info = {
    app: exited ? `exited: ${JSON.stringify(exited)}` : `running (pid ${app.pid})`,
    processes: ps(`Get-CimInstance Win32_Process | Where-Object { $_.Name -match 'gromit|msedgewebview2' } | ForEach-Object { "$($_.ProcessId) $($_.Name) $($_.CommandLine)" }`).split(/\r?\n/).slice(0, 12),
    devToolsPort: ps(`Get-ChildItem -Recurse -Filter DevToolsActivePort -Path "$env:LOCALAPPDATA\com.gromit.reader" -ErrorAction SilentlyContinue | ForEach-Object { "$($_.FullName): $(Get-Content $_.FullName -Raw)" }`),
    windows: ps(`Get-Process | Where-Object { $_.MainWindowTitle } | ForEach-Object { "$($_.ProcessName): $($_.MainWindowTitle)" }`),
    events: ps(`Get-WinEvent -LogName Application -MaxEvents 8 -ErrorAction SilentlyContinue | Where-Object { $_.LevelDisplayName -eq 'Error' } | ForEach-Object { "$($_.ProviderName): $($_.Message.Substring(0, [Math]::Min(300, $_.Message.Length)))" }`),
  };
  ps(`Add-Type -AssemblyName System.Windows.Forms, System.Drawing; $b = [System.Windows.Forms.SystemInformation]::VirtualScreen; $bmp = New-Object System.Drawing.Bitmap $b.Width, $b.Height; $g = [System.Drawing.Graphics]::FromImage($bmp); $g.CopyFromScreen($b.Left, $b.Top, 0, 0, $bmp.Size); $bmp.Save("${path.join(out, "0-desktop.png")}")`);
  return info;
}
const stop = () => {
  try {
    execFileSync("taskkill", ["/PID", String(app.pid), "/T", "/F"], { stdio: "ignore" });
  } catch {}
};

// ---- CDP -----------------------------------------------------------------------

async function targets() {
  return (await fetch(`http://127.0.0.1:${PORT}/json/list`)).json();
}

async function attach(target) {
  const ws = new WebSocket(target.webSocketDebuggerUrl);
  await new Promise((r, e) => {
    ws.onopen = r;
    ws.onerror = e;
  });
  let id = 0;
  const pending = new Map();
  const events = [];
  ws.onmessage = (m) => {
    const msg = JSON.parse(m.data);
    if (msg.id && pending.has(msg.id)) {
      pending.get(msg.id)(msg);
      pending.delete(msg.id);
    } else events.push(msg);
  };
  const send = (method, params = {}, ms = 30_000) =>
    timeout(
      new Promise((resolve, reject) => {
        const n = ++id;
        pending.set(n, (m) => (m.error ? reject(new Error(`${method}: ${m.error.message}`)) : resolve(m.result)));
        ws.send(JSON.stringify({ id: n, method, params }));
      }),
      ms,
      method,
    );
  const evaluate = async (expression, ms = 30_000) => {
    const r = await send("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true }, ms);
    if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description ?? r.exceptionDetails.text);
    return r.result.value;
  };
  return { send, evaluate, events, close: () => ws.close() };
}

// ---- A stand-in for the browser's sharing Hachidori, on the relay's /host ------

function relayHost(origin) {
  return timeout(new Promise((resolve, reject) => {
    const sock = net.connect(8771, "127.0.0.1");
    const frames = [];
    let buf = Buffer.alloc(0);
    let open = false;
    sock.on("error", reject);
    sock.on("connect", () =>
      sock.write(
        `GET /host HTTP/1.1\r\nHost: 127.0.0.1:8771\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n` +
          `Sec-WebSocket-Key: ${crypto.randomBytes(16).toString("base64")}\r\nSec-WebSocket-Version: 13\r\nOrigin: ${origin}\r\n\r\n`,
      ),
    );
    sock.on("data", (d) => {
      buf = Buffer.concat([buf, d]);
      if (!open) {
        const end = buf.indexOf("\r\n\r\n");
        if (end < 0) return;
        const status = buf.subarray(0, end).toString().split("\r\n")[0];
        if (!status.includes(" 101 ")) return reject(new Error(status));
        open = true;
        buf = buf.subarray(end + 4);
        resolve({ frames, close: () => sock.destroy() });
        console.log(`relay: connected to /host as ${origin}`);
      }
      // Server frames are unmasked; the relay sends each message whole.
      while (buf.length >= 2) {
        let len = buf[1] & 0x7f;
        let at = 2;
        if (len === 126) {
          if (buf.length < 4) return;
          len = buf.readUInt16BE(2);
          at = 4;
        } else if (len === 127) {
          if (buf.length < 10) return;
          len = Number(buf.readBigUInt64BE(2));
          at = 10;
        }
        if (buf.length < at + len) return;
        if ((buf[0] & 0x0f) === 1) frames.push(JSON.parse(buf.subarray(at, at + len).toString("utf8")));
        buf = buf.subarray(at + len);
      }
    });
  }), 10_000, "connecting to the relay");
}

// ---- The run -------------------------------------------------------------------

let main;
Object.assign(report, { exe, data });
try {
  const list = await until(async () => {
    const t = await targets();
    return t.some((x) => x.type === "page" && /tauri\.localhost|tauri:\/\//.test(x.url)) && t;
  }, 90_000);
  check("app window opened (WebView2 debugging port answers)", list, list ? list.map((t) => `${t.type} ${t.url}`) : "no targets");
  if (!list) {
    report.diagnosis = diagnose();
    console.log(JSON.stringify(report.diagnosis, null, 2));
    throw new Error("the app never opened");
  }
  const mainTarget = list.find((t) => t.type === "page" && /tauri\.localhost|tauri:\/\//.test(t.url));
  const base = `${new URL(mainTarget.url).origin}/`;
  main = await attach(mainTarget);
  await main.send("Runtime.enable");
  await main.send("Page.enable");
  const shot = async (name) => {
    try {
      const { data: png } = await main.send("Page.captureScreenshot", { format: "png" }, 20_000);
      fs.writeFileSync(path.join(out, `${name}.png`), Buffer.from(png, "base64"));
    } catch (e) {
      check(`screenshot ${name}`, false, String(e), false);
    }
  };
  const invoke = (cmd, args = {}) => main.evaluate(`window.__TAURI_INTERNALS__.invoke(${JSON.stringify(cmd)}, ${JSON.stringify(args)})`);
  const call = (cmd, args = {}, ms = 30_000) => main.evaluate(`window.__TAURI_INTERNALS__.invoke("call", ${JSON.stringify({ cmd, args })})`, ms);
  const go = (route) => main.send("Page.navigate", { url: new URL(route, base).href });

  // The book from the command line opens in the reader.
  const opened = await until(
    () => main.evaluate(`location.pathname === "/read" && document.querySelector(".content")?.textContent.length > 100 && document.querySelector(".content").textContent.trim().slice(0, 30)`),
    45_000,
  );
  check("book from the command line opens in the reader", opened, opened);
  // By now the UI has started Hachidori's engine window; a window built on
  // the main thread would have hung every command after it.
  const answers = await call("list_books", {}, 10_000).then(() => true, (e) => String(e));
  check("the app's commands still answer", answers === true, answers);
  if (answers !== true) throw new Error("the app stopped answering");
  if (!opened) {
    report.libraryState = await main
      .evaluate(`JSON.stringify({ url: location.href, errors: document.querySelector(".errors")?.innerText ?? null, books: document.querySelectorAll(".grid .book").length })`)
      .catch((e) => String(e));
    report.consoleSoFar = main.events
      .filter((e) => e.method === "Runtime.consoleAPICalled" || e.method === "Runtime.exceptionThrown")
      .map((e) => e.params.exceptionDetails?.exception?.description ?? `${e.params.type}: ${e.params.args?.map((a) => a.value ?? a.description).join(" ")}`)
      .slice(0, 20);
    console.log(report.libraryState, report.consoleSoFar);
    // Open it directly, to go on with the rest.
    const book = (await call("list_books"))[0];
    if (book) await go(`/read?id=${encodeURIComponent(book.id)}`);
    await until(() => main.evaluate(`document.querySelector(".content")?.textContent.length > 100`), 30_000);
  }
  await sleep(2500);
  const vertical = await main.evaluate(`getComputedStyle(document.querySelector(".content")).writingMode`).catch(() => null);
  check("vertical text", vertical === "vertical-rl", vertical);
  await shot("1-reader");

  // The window title Tidepool sees.
  const title = (() => {
    try {
      return execFileSync("powershell", ["-NoProfile", "-Command", `(Get-Process -Id ${app.pid}).MainWindowTitle`], { encoding: "utf8" }).trim();
    } catch (e) {
      return String(e);
    }
  })();
  check("window title names the book (for Tidepool)", /羅生門/.test(title), `${title} · process ${path.basename(exe)}`, false);

  // Hachidori: the extension, its engine page and its content script.
  const all = await targets();
  report.targets = all.map((t) => ({ type: t.type, url: t.url, title: t.title }));
  const extTargets = all.filter((t) => t.url.startsWith(`chrome-extension://${HACHIDORI_ID}/`));
  check("Hachidori's pages and worker are running", extTargets.length > 0, extTargets.length ? extTargets.map((t) => `${t.type} ${t.url.replace(`chrome-extension://${HACHIDORI_ID}/`, "")} "${t.title}"`) : all.map((t) => `${t.type} ${t.url}`));
  const status = await until(async () => {
    const info = await invoke("hachidori_info");
    return info?.status && info.status.state !== "starting" ? info : null;
  }, 60_000);
  check("Hachidori's engine reports in", status && status.status.state !== "error", status ?? "still starting after 60 s");
  report.hachidori = status;
  const worlds = main.events
    .filter((e) => e.method === "Runtime.executionContextCreated")
    .map((e) => e.params.context)
    .filter((c) => c.auxData?.type === "isolated")
    .map((c) => `${c.name} (${c.origin})`);
  check("Hachidori's content script runs in the reader", worlds.some((w) => w.includes(HACHIDORI_ID) || /hachidori/i.test(w)), worlds);

  // The relay, and Gromit's Hachidori linking through it.
  const relay = await invoke("relay_status");
  check("Gromit's relay is running", relay === "Running", relay);
  try {
    const host = await relayHost("chrome-extension://e2e-sharing-host");
    const listening = await until(() => host.frames.find((f) => f.kind === "listening"), 5000, 100);
    check("a sharing Hachidori can connect to the relay", listening, listening);
    // Gromit's host page retries its link every 15 s.
    const joined = await until(() => host.frames.find((f) => f.kind === "client-open"), 45_000, 250);
    check("Gromit's Hachidori links through the relay", joined && joined.origin === `chrome-extension://${HACHIDORI_ID}`, joined ?? "no link attempt in 45 s");
    const hello = await until(() => host.frames.find((f) => f.kind === "client-text"), 10_000, 250);
    check("…and speaks Hachidori's sharing protocol", hello, hello ? String(hello.text).slice(0, 160) : "nothing sent");
    const name = (() => {
      try {
        return JSON.parse(hello.text).name;
      } catch {
        return null;
      }
    })();
    check("…as Gromit Reader", name === "Gromit Reader", name);
    host.close();
  } catch (e) {
    check("a sharing Hachidori can connect to the relay", false, String(e));
  }

  // Claude Code from npm (claude.cmd).
  const claude = await call("claude_status").catch((e) => ({ error: String(e) }));
  check("Claude Code found through claude.cmd", claude?.available, claude, false);

  // Manga OCR: the model download, then a page read.
  const imported = await call("import_books", { paths: [cbz] });
  const manga = imported.books?.[0];
  check("comic imports", manga, imported.errors);
  await call("ocr_download");
  const model = await until(async () => {
    const s = await call("ocr_status");
    return s.available || s.download?.error ? s : null;
  }, 180_000, 1000);
  check("OCR model downloads", model?.available, model?.download ?? "timed out");
  const started = Date.now();
  const page = await call("comic_text", { id: manga.id, page: 0 }, 120_000).catch((e) => ({ error: String(e) }));
  const text = (page?.lines ?? []).map((l) => l.text).join(" ");
  check("OCR reads a manga page", /今日は/.test(text) && /天気/.test(text), `${text} (${Date.now() - started} ms)`);
  await go(`/manga?id=${encodeURIComponent(manga.id)}`);
  await until(() => main.evaluate(`document.querySelectorAll(".region").length > 0`), 30_000);
  await sleep(1000);
  await shot("2-manga-ocr");

  // The mokuro.moe catalog.
  // { series, fetchedAt }: the catalog as fetched, or from the cache.
  const library = await call("moe_library").catch((e) => String(e));
  const series = library?.series;
  check("mokuro.moe catalog loads", Array.isArray(series) && series.length > 100, Array.isArray(series) ? `${series.length} series` : String(library).slice(0, 200), false);
  await go("/mokuro");
  await until(() => main.evaluate(`document.querySelectorAll(".series").length > 0`), 30_000);
  await sleep(3000);
  await shot("3-catalog");

  await go("/settings");
  await sleep(4000);
  await shot("4-settings");
  await go("/");
  await sleep(3000);
  await shot("5-library");

  const errors = main.events
    .filter((e) => e.method === "Runtime.exceptionThrown" || (e.method === "Runtime.consoleAPICalled" && e.params.type === "error"))
    .map((e) => e.params.exceptionDetails?.exception?.description ?? e.params.args?.map((a) => a.value ?? a.description).join(" "));
  check("no page errors", errors.length === 0, errors.slice(0, 10), false);
} catch (e) {
  check("run finished", false, String(e?.stack ?? e));
} finally {
  main?.close();
  stop();
  save();
}
const failed = checks.filter((c) => c.required && !c.ok);
console.log(`\n${checks.filter((c) => c.ok).length} passed, ${failed.length} failed, ${checks.filter((c) => !c.required && !c.ok).length} warnings`);
process.exit(failed.length ? 1 : 0);
