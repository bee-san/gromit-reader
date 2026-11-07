#!/usr/bin/env node
// Opens a book in Gromit Reader's real frontend in headless Chromium and saves
// screenshots: the library, the reader's first page, and the page after some
// page turns. See reader-harness.mjs for how the backend is stood in for.
//
//   npm run dev          (in another terminal: the Vite dev server on port 1420)
//   node scripts/dev/reader-preview.mjs book.epub [--out dir] [--turns 5] [--horizontal]

import { spawnSync } from "node:child_process";
import fs from "node:fs/promises";
import os from "node:os";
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
const epub = positionals[0] && path.resolve(positionals[0]);
if (!epub) {
  console.error("usage: node scripts/dev/reader-preview.mjs book.epub [--out dir] [--turns 5] [--horizontal]");
  process.exit(2);
}
const APP = "http://localhost:1420";
if (!(await fetch(APP).then((r) => r.ok, () => false))) {
  console.error(`Nothing is serving ${APP}. Start it with: npm run dev`);
  process.exit(1);
}

// What open_book would return, from the real parser.
const root = path.resolve(import.meta.dirname, "..", "..");
const dump = spawnSync("cargo", ["test", "--quiet", "parses_a_real_book", "--", "--ignored", "--nocapture"], {
  cwd: path.join(root, "src-tauri"),
  env: { ...process.env, GROMIT_TEST_EPUB: epub },
  encoding: "utf8",
});
const line = dump.stdout.split("\n").find((l) => l.startsWith("BOOK_JSON "));
if (!line) {
  console.error(dump.stdout + dump.stderr);
  process.exit(1);
}
const temp = await fs.mkdtemp(path.join(os.tmpdir(), "gromit-preview-"));
const bookJson = path.join(temp, "book.json");
await fs.writeFile(bookJson, line.slice("BOOK_JSON ".length));

const out = path.resolve(values.out);
await fs.mkdir(out, { recursive: true });
const page = await launch({
  bookJson,
  epub,
  initial: values.horizontal ? { vertical: false } : undefined,
});
const ready = `location.pathname === "/read" && !document.querySelector(".loading") && document.querySelector(".content")?.childNodes.length > 0`;
try {
  await page.goto(`${APP}/`);
  await page.waitFor(`document.querySelectorAll(".book").length > 0`);
  await page.screenshot(path.join(out, "library.png"));
  await page.click(".book");
  await page.waitFor(ready);
  await page.screenshot(path.join(out, "reader-start.png"));
  for (let i = 0; i < Number(values.turns); i++) {
    await page.key(values.horizontal ? "ArrowRight" : "ArrowLeft");
    await page.waitFor(`!document.querySelector(".loading")`);
  }
  await page.screenshot(path.join(out, "reader-turned.png"));
  const log = await page.evaluate("window.__MOCK__.log");
  console.log(`${log.length} pages logged: ${log.map((l) => `${l.chapter}/${l.page} ${l.chars}字`).join(", ")}`);
  console.log(`Screenshots in ${out}`);
  const errors = page.console.filter((l) => l.startsWith("error") || (l.startsWith("exception") && !l.includes("unregisterListener")));
  if (errors.length) console.log(`Console errors:\n${errors.join("\n")}`);
} finally {
  await page.close();
  await fs.rm(temp, { recursive: true, force: true });
}
