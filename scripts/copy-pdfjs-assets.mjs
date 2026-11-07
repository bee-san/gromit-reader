#!/usr/bin/env node
// Copies the files PDF.js loads at run time into static/pdfjs/, so the app
// serves them itself: character maps (Japanese PDFs whose fonts aren't
// embedded need these for their text), the standard fonts, the wasm image
// decoders (JPEG 2000, JBIG2, common in scans) and colour profiles. Runs
// before `npm run dev` and `npm run build`; skipped when already current.

import fs from "node:fs/promises";
import path from "node:path";

const root = path.resolve(import.meta.dirname, "..");
const from = path.join(root, "node_modules", "pdfjs-dist");
const to = path.join(root, "static", "pdfjs");
const { version } = JSON.parse(await fs.readFile(path.join(from, "package.json"), "utf8"));
const stamp = path.join(to, "VERSION");

if ((await fs.readFile(stamp, "utf8").catch(() => "")) !== version) {
  await fs.rm(to, { recursive: true, force: true });
  for (const dir of ["cmaps", "standard_fonts", "wasm", "iccs"]) {
    await fs.cp(path.join(from, dir), path.join(to, dir), { recursive: true });
  }
  await fs.writeFile(stamp, version);
  console.log(`Copied PDF.js ${version} assets to static/pdfjs/`);
}
