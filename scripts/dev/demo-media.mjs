#!/usr/bin/env node
// Makes the screenshots and GIFs in docs/media from real books, by driving the
// frontend in headless Chromium against the real backend (reader-harness.mjs).
// Needs the Vite dev server (npm run dev) and ffmpeg. The first book is the one
// read; Insights shows a sample reading history this script adds. Public-domain
// Aozora Bunko books are a good choice.
//
//   node scripts/dev/demo-media.mjs --out docs/media neko.epub botchan.epub rashomon.epub

import { execFileSync } from "node:child_process";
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
const out = path.resolve(values.out);
const temp = await fs.mkdtemp(path.join(os.tmpdir(), "gromit-media-"));
await fs.mkdir(out, { recursive: true });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

/** Turns PNG frames into a GIF, each frame shown for `seconds`. */
async function gif(frames, file, seconds = 1.1) {
  const list = path.join(temp, "frames.txt");
  const lines = frames.flatMap((f) => [`file '${f}'`, `duration ${seconds}`]);
  lines.push(`file '${frames.at(-1)}'`);
  await fs.writeFile(list, lines.join("\n"));
  execFileSync("ffmpeg", [
    "-y", "-loglevel", "error", "-f", "concat", "-safe", "0", "-i", list,
    "-vf", "fps=10,scale=960:-1:flags=lanczos,split[a][b];[a]palettegen=max_colors=160[p];[b][p]paletteuse=dither=bayer:bayer_scale=4",
    "-loop", "0", file,
  ]);
}

/** A sample reading history: about ten weeks, most days, a current streak. */
async function seedHistory(p, books) {
  const now = Date.now();
  let rand = 7;
  const rnd = () => (rand = (rand * 16807) % 2147483647) / 2147483647;
  for (let day = 70; day >= 1; day--) {
    if (day > 4 && rnd() < 0.25) continue;
    const book = books[day > 40 && books[1] ? 1 : 0];
    const minutes = Math.round(10 + rnd() * 70);
    const start = new Date(now - day * 86_400_000);
    start.setHours(20, 0, 0, 0);
    for (let m = 0, t = start.getTime(); m < minutes; m += 2, t += 120_000) {
      await p.call("log_page", { page: { bookId: book.id, chapter: 1, page: 0, pagesInChapter: 20, chars: 240 + Math.round(rnd() * 60), words: 0, mode: "reader", text: "", startedAt: t, endedAt: t + 120_000 } });
    }
  }
  const progress = [0.34, 0.62, 1];
  for (const [i, b] of books.entries()) {
    await p.call("save_position", { id: b.id, position: { chapter: 0, chapterChar: 0, beforeChar: false, chapterProgress: 0, progress: progress[i] ?? 0 } });
  }
  if (books[2]) await p.call("set_finished", { id: books[2].id, finished: true });
}

const p = await launch({ books: positionals });
const frames = [];
let frameNo = 0;
async function frame() {
  const file = path.join(temp, `f${String(frameNo++).padStart(3, "0")}.png`);
  await p.screenshot(file);
  frames.push(file);
}
async function caption(text) {
  await p.evaluate(`(() => {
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
/** Marks the sentence the reader keeps on screen, with the CSS Highlight API (no DOM changes). */
async function markSentence(text) {
  await p.evaluate(`(() => {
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
const first = p.books.find((b) => b.path === path.resolve(positionals[0])) ?? p.books[0];
const ordered = [first, ...p.books.filter((b) => b !== first)];

try {
  await seedHistory(p, ordered);

  // Reading: vertical text, page turns, keeping your place.
  await p.goto(`${APP}/read?id=${first.id}`);
  await p.waitFor(settled);
  await sleep(600);
  for (let i = 0; i < 2; i++) {
    await p.key("ArrowLeft");
    await sleep(1600);
  }
  await p.screenshot(path.join(out, "reader-vertical.png"));
  await frame();
  for (let i = 0; i < 5; i++) {
    await p.key("ArrowLeft");
    await sleep(1400);
    await frame();
  }
  await gif(frames.splice(0), path.join(out, "page-turns.gif"), 1.0);

  const firstText = await p.evaluate(`(() => { const f = document.querySelector(".flow"), r = f.getBoundingClientRect(); const c = document.caretRangeFromPoint(r.right - 6, r.top + 6); return c.startContainer.data.slice(c.startOffset, c.startOffset + 14); })()`);
  await markSentence(firstText);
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
    await p.evaluate(action);
    await sleep(700);
    await markSentence(firstText);
    await caption(label);
    await frame();
  }
  await gif(frames.splice(0), path.join(out, "keep-your-place.gif"), 1.3);
  await caption("");
  await p.evaluate(`CSS.highlights.clear()`);

  // A highlight, made by selecting text, with the selection bar showing.
  // The first character on the page (top of the rightmost line), then drag down that line.
  const r = JSON.parse(await p.evaluate(`(() => { const f = document.querySelector(".flow").getBoundingClientRect(); const c = document.caretRangeFromPoint(f.right - 12, f.top + 12); const rg = document.createRange(); rg.setStart(c.startContainer, c.startOffset); rg.setEnd(c.startContainer, Math.min(c.startOffset + 1, c.startContainer.length)); return JSON.stringify(rg.getBoundingClientRect()); })()`));
  await p.drag({ x: r.x + r.width / 2, y: r.y + r.height / 2 }, { x: r.x + r.width / 2, y: r.y + 260 });
  await sleep(400);
  await p.screenshot(path.join(out, "highlighting.png"));
  await p.click(".swatch-yellow");
  await sleep(300);

  // Horizontal text.
  await p.evaluate(`[...document.querySelectorAll(".seg .gel")].find(b => b.textContent === "横書き").click()`);
  await sleep(700);
  await p.screenshot(path.join(out, "reader-horizontal.png"));
  await p.evaluate(`[...document.querySelectorAll(".seg .gel")].find(b => b.textContent === "縦書き").click()`);
  await sleep(700);

  // Notes.
  await p.click(".mark");
  await p.evaluate(`[...document.querySelectorAll(".tools > .gel")].find(b => b.textContent.trim() === "Notes").click()`);
  await sleep(300);
  await p.evaluate(`document.querySelector(".notes textarea").focus()`);
  await p.type("吾輩 — the cat's pompous \"I\". 書生: a student lodger who did chores for his keep.");
  await p.click(".notes .save .gel");
  await sleep(400);
  await p.screenshot(path.join(out, "notes.png"));
  await p.key("Escape");

  // Full screen, with the settings & stats drawer.
  await p.key("F11");
  await sleep(500);
  await p.click('[aria-label="Reader settings and stats"]');
  await sleep(500);
  await p.screenshot(path.join(out, "fullscreen-drawer.png"));
  await p.key("Escape");
  await p.key("Escape");

  // VN mode.
  await p.goto(`${APP}/vn?id=${first.id}`);
  await p.waitFor(`document.querySelector(".line span")?.textContent.length > 0`, 20000);
  for (let i = 0; i < 3; i++) {
    await sleep(900);
    await p.key(" ");
  }
  await p.evaluate(`[...document.querySelectorAll(".tog")].find(b => b.textContent.includes("Backlog")).click()`);
  await sleep(700);
  await p.screenshot(path.join(out, "vn-mode.png"));

  // The other screens.
  for (const [route, file, wait] of [
    ["/", "library.png", `document.querySelectorAll(".grid .book").length > 0`],
    ["/highlights", "highlights.png", `document.querySelector(".item")`],
    ["/insights", "insights.png", `document.querySelector(".tile")`],
    ["/settings", "settings.png", `document.querySelector("#s-ai")`],
  ]) {
    await p.goto(`${APP}${route}`);
    await p.waitFor(wait);
    await sleep(1500);
    await p.screenshot(path.join(out, file));
  }
  // The Japanese interface.
  await p.evaluate(`[...document.querySelectorAll(".lang button")][1].click()`);
  await p.goto(`${APP}/`);
  await sleep(1500);
  await p.screenshot(path.join(out, "library-ja.png"));
  console.log(`Wrote ${(await fs.readdir(out)).join(", ")} to ${out}`);
} finally {
  await p.close();
  await fs.rm(temp, { recursive: true, force: true });
}
