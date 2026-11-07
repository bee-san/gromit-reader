#!/usr/bin/env node
// Opens a book in Gromit Reader's real frontend and backend, in headless
// Chromium, and saves screenshots: the library, the first page, and the page
// after some page turns. See reader-harness.mjs.
//
//   npm run dev          (in another terminal: the Vite dev server on port 1420)
//   node scripts/dev/reader-preview.mjs book.epub [--out dir] [--turns 5] [--horizontal]

import fs from "node:fs/promises";
import path from "node:path";
import process from "node:process";
import { parseArgs } from "node:util";
import { launch } from "./reader-harness.mjs";

const { values, positionals } = parseArgs({
  allowPositionals: true,
  options: {
    out: { type: "string", default: "." },
    turns: { type: "string", default: "5" },
    horizontal: { type: "boolean", default: false },
  },
});
const file = positionals[0] && path.resolve(positionals[0]);
if (!file) {
  console.error("usage: node scripts/dev/reader-preview.mjs book.epub [--out dir] [--turns 5] [--horizontal]");
  process.exit(2);
}
const APP = "http://localhost:1420";
if (!(await fetch(APP).then((r) => r.ok, () => false))) {
  console.error(`Nothing is serving ${APP}. Start it with: npm run dev`);
  process.exit(1);
}

const out = path.resolve(values.out);
await fs.mkdir(out, { recursive: true });
const page = await launch({ books: [file] });
const book = page.books[0];
if (values.horizontal) await page.call("set_book_vertical", { id: book.id, vertical: false });
const reader = book.format === "epub" ? "read" : "manga";
const ready =
  reader === "read"
    ? `!document.querySelector(".loading") && document.querySelector(".content")?.childNodes.length > 0`
    : `!document.querySelector(".loading") && document.querySelector(".count")`;
try {
  await page.goto(`${APP}/`);
  await page.waitFor(`document.querySelectorAll(".grid .book").length > 0`);
  await page.screenshot(path.join(out, "library.png"));
  await page.goto(`${APP}/${reader}?id=${encodeURIComponent(book.id)}`);
  await page.waitFor(ready, 30000);
  await page.screenshot(path.join(out, "reader-start.png"));
  for (let i = 0; i < Number(values.turns); i++) {
    await page.key(values.horizontal ? "ArrowRight" : "ArrowLeft");
    await page.waitFor(`!document.querySelector(".loading")`);
  }
  await page.screenshot(path.join(out, "reader-turned.png"));
  const stats = await page.call("reading_stats", { tzOffsetMin: 0 });
  console.log(`Logged: ${JSON.stringify(stats.books.map((b) => ({ title: b.title, chars: b.chars, seconds: b.seconds })))}`);
  console.log(`Screenshots in ${out}`);
  const errors = page.console.filter((l) => l.startsWith("error") || l.startsWith("exception"));
  if (errors.length) console.log(`Console errors:\n${errors.join("\n")}`);
} finally {
  await page.close();
}
