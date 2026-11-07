#!/usr/bin/env node
// Makes the screenshots and GIFs in docs/media from real books, by driving the
// frontend in headless Chromium (see reader-harness.mjs). Needs the Vite dev
// server (npm run dev) and ffmpeg. The first book is the one that gets read;
// public-domain Aozora Bunko books are a good choice.
//
//   node scripts/dev/demo-media.mjs --out docs/media neko.epub botchan.epub rashomon.epub

import { execFileSync, spawnSync } from "node:child_process";
import fs from "node:fs/promises";
import os from "node:os";
import path from "node:path";
import process from "node:process";
import { parseArgs } from "node:util";
import { launch } from "./reader-harness.mjs";

const { values, positionals } = parseArgs({ allowPositionals: true, options: { out: { type: "string", default: "docs/media" } } });
if (positionals.length === 0) {
  console.error("usage: node scripts/dev/demo-media.mjs [--out dir] book.epub [more.epub…]");
  process.exit(2);
}
const APP = "http://localhost:1420";
if (!(await fetch(APP).then((r) => r.ok, () => false))) {
  console.error(`Nothing is serving ${APP}. Start it with: npm run dev`);
  process.exit(1);
}
const root = path.resolve(import.meta.dirname, "..", "..");
const out = path.resolve(values.out);
const temp = await fs.mkdtemp(path.join(os.tmpdir(), "gromit-media-"));
await fs.mkdir(out, { recursive: true });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

// What open_book returns for each book, from the real parser.
const books = [];
for (const [i, file] of positionals.entries()) {
  const epub = path.resolve(file);
  const run = spawnSync("cargo", ["test", "--quiet", "parses_a_real_book", "--", "--ignored", "--nocapture"], {
    cwd: path.join(root, "src-tauri"),
    env: { ...process.env, GROMIT_TEST_EPUB: epub },
    encoding: "utf8",
  });
  const line = run.stdout.split("\n").find((l) => l.startsWith("BOOK_JSON "));
  if (!line) throw new Error(`couldn't parse ${epub}:\n${run.stderr}`);
  const bookJson = path.join(temp, `book${i}.json`);
  await fs.writeFile(bookJson, line.slice("BOOK_JSON ".length));
  books.push({ bookJson, epub });
}

/** Turns PNG frames into a GIF, each frame shown for `seconds`. */
function gif(frames, file, seconds = 1.1) {
  const list = path.join(temp, "frames.txt");
  const lines = frames.flatMap((f) => [`file '${f}'`, `duration ${seconds}`]);
  lines.push(`file '${frames.at(-1)}'`);
  return fs.writeFile(list, lines.join("\n")).then(() =>
    execFileSync("ffmpeg", [
      "-y", "-loglevel", "error", "-f", "concat", "-safe", "0", "-i", list,
      "-vf", "fps=10,scale=960:-1:flags=lanczos,split[a][b];[a]palettegen=max_colors=160[p];[b][p]paletteuse=dither=bayer:bayer_scale=4",
      "-loop", "0", file,
    ]),
  );
}

const progressShown = [0.34, 0.62, 1];
const page = await launch({
  books,
  // A reading history, so the library shows progress and the reader can estimate time left.
  edit: (json, i) => {
    json.charsPerHour = 9000;
    json.book.progress = progressShown[i] ?? 0;
    json.book.lastOpenedAt = Date.now() - i * 86_400_000;
  },
});
const frames = [];
let frameNo = 0;
async function frame() {
  const file = path.join(temp, `f${String(frameNo++).padStart(3, "0")}.png`);
  await page.screenshot(file);
  frames.push(file);
}
async function caption(text) {
  await page.evaluate(`(() => {
    let c = document.getElementById("demo-caption");
    if (!c) {
      c = document.createElement("div");
      c.id = "demo-caption";
      c.style.cssText = "position:fixed;left:50%;bottom:64px;transform:translateX(-50%);z-index:9999;padding:8px 18px;border-radius:999px;background:rgba(6,30,52,.82);color:#fff;font:600 15px 'Segoe UI',sans-serif;box-shadow:0 6px 18px rgba(0,0,0,.3)";
      document.body.append(c);
    }
    c.textContent = ${JSON.stringify(text)};
    c.hidden = ${JSON.stringify(!text)};
  })()`);
}
/** Marks the sentence the reader is keeping on screen, with the CSS Highlight API (no DOM changes). */
async function markSentence(text) {
  await page.evaluate(`(() => {
    if (!document.getElementById("demo-style")) {
      const s = document.createElement("style");
      s.id = "demo-style";
      s.textContent = "::highlight(demo) { background: rgba(255, 214, 64, .75); }";
      document.head.append(s);
    }
    const t = ${JSON.stringify(text)};
    const w = document.createTreeWalker(document.querySelector(".content"), NodeFilter.SHOW_TEXT);
    for (let n = w.nextNode(); n; n = w.nextNode()) {
      const i = n.data.indexOf(t);
      if (i >= 0) { const r = new Range(); r.setStart(n, i); r.setEnd(n, i + t.length); CSS.highlights.set("demo", new Highlight(r)); return; }
    }
  })()`);
}
const settled = `!document.querySelector(".loading") && document.querySelector(".content")?.childNodes.length > 0`;

try {
  // The library, and the Hachidori link.
  await page.goto(`${APP}/`);
  await page.waitFor(`document.querySelectorAll(".book img").length === ${books.length} && [...document.querySelectorAll(".book img")].every(i => i.complete)`);
  await sleep(500);
  await page.screenshot(path.join(out, "library.png"));
  await page.click(".hachidori .chip");
  await sleep(300);
  await page.screenshot(path.join(out, "hachidori-link.png"));
  await page.click(".hachidori .scrim");

  // Reading in vertical text.
  await page.click(".book");
  await page.waitFor(`location.pathname === "/read" && ${settled}`);
  await sleep(600);
  for (let i = 0; i < 2; i++) {
    await page.key("ArrowLeft");
    await sleep(1600);
  }
  await page.screenshot(path.join(out, "reader-vertical.png"));

  // GIF: turning pages.
  await frame();
  for (let i = 0; i < 5; i++) {
    await page.key("ArrowLeft");
    await sleep(1600);
    await frame();
  }
  await gif(frames.splice(0), path.join(out, "page-turns.gif"), 1.0);

  // GIF: the same sentence stays on screen through every layout change.
  const first = await page.evaluate(`(() => { const f = document.querySelector(".flow"), r = f.getBoundingClientRect(); const c = document.caretRangeFromPoint(r.right - 6, r.top + 6); return c.startContainer.data.slice(c.startOffset, c.startOffset + 14); })()`);
  await markSentence(first);
  await caption("Your place");
  await frame();
  for (const [label, action] of [
    ["A+  bigger text", `document.querySelector('[aria-label="Larger text"]').click()`],
    ["A+  bigger again", `document.querySelector('[aria-label="Larger text"]').click()`],
    ["横書き  horizontal", `[...document.querySelectorAll(".seg .gel")].find(b => b.textContent === "横書き").click()`],
    ["Furigana off", `document.querySelector(".furigana").click()`],
    ["縦書き  vertical again", `[...document.querySelectorAll(".seg .gel")].find(b => b.textContent === "縦書き").click()`],
    ["Furigana on, A− A−", `document.querySelector(".furigana").click(); document.querySelector('[aria-label="Smaller text"]').click(); document.querySelector('[aria-label="Smaller text"]').click()`],
  ]) {
    await page.evaluate(action);
    await sleep(700);
    await markSentence(first);
    await caption(label);
    await frame();
  }
  await gif(frames.splice(0), path.join(out, "keep-your-place.gif"), 1.3);
  await caption("");
  await page.evaluate(`CSS.highlights.clear()`);

  // Horizontal text.
  await page.evaluate(`[...document.querySelectorAll(".seg .gel")].find(b => b.textContent === "横書き").click()`);
  await sleep(700);
  await page.screenshot(path.join(out, "reader-horizontal.png"));
  await page.evaluate(`[...document.querySelectorAll(".seg .gel")].find(b => b.textContent === "縦書き").click()`);
  await sleep(700);

  // Notes and a bookmark.
  await page.click(".mark");
  await page.evaluate(`[...document.querySelectorAll(".tools > .gel")].find(b => b.textContent.trim() === "Notes").click()`);
  await sleep(300);
  await page.evaluate(`document.querySelector(".notes textarea").focus()`);
  await page.type("吾輩 — the cat's pompous \"I\". 書生: a student lodger who did chores for his keep.");
  await page.click(".notes .save .gel");
  await sleep(400);
  await page.screenshot(path.join(out, "notes.png"));
  await page.key("Escape");

  // Full screen, with the settings & stats drawer.
  await page.key("F11");
  await sleep(500);
  await page.click('[aria-label="Reader settings and stats"]');
  await sleep(500);
  await page.screenshot(path.join(out, "fullscreen-drawer.png"));
  console.log(`Wrote ${(await fs.readdir(out)).join(", ")} to ${out}`);
} finally {
  await page.close();
  await fs.rm(temp, { recursive: true, force: true });
}
