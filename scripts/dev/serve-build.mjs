#!/usr/bin/env node
// Serves the production build (build/, from `npm run build`) the way the app
// does: with the Content-Security-Policy from src-tauri/tauri.conf.json, plus
// hashes for the inline scripts, as Tauri adds them. Point the reader harness
// at it to check that nothing the app needs is blocked. `extraConnect` lets
// the harness reach its dev server.
//
//   import { serveBuild } from "./serve-build.mjs";
//   const { url, close } = await serveBuild({ extraConnect: "http://127.0.0.1:*" });

import crypto from "node:crypto";
import fs from "node:fs/promises";
import http from "node:http";
import path from "node:path";

const root = path.resolve(import.meta.dirname, "..", "..");
const TYPES = {
  ".html": "text/html", ".js": "text/javascript", ".mjs": "text/javascript", ".css": "text/css", ".json": "application/json",
  ".png": "image/png", ".svg": "image/svg+xml", ".wasm": "application/wasm", ".bcmap": "application/octet-stream",
  ".pfb": "application/octet-stream", ".ttf": "font/ttf", ".icc": "application/octet-stream",
};

export async function serveBuild({ port = 0, extraConnect = "" } = {}) {
  const dir = path.join(root, "build");
  const conf = JSON.parse(await fs.readFile(path.join(root, "src-tauri", "tauri.conf.json"), "utf8"));
  const csp = { ...conf.app.security.csp };
  if (extraConnect) csp["connect-src"] += ` ${extraConnect}`;
  const policyFor = (html) => {
    const hashes = [...html.matchAll(/<script(?![^>]*\bsrc=)[^>]*>([\s\S]*?)<\/script>/g)].map(
      (m) => `'sha256-${crypto.createHash("sha256").update(m[1]).digest("base64")}'`,
    );
    const p = { ...csp, "script-src": [csp["script-src"], ...hashes].join(" ") };
    return Object.entries(p).map(([k, v]) => `${k} ${v}`).join("; ");
  };
  const server = http.createServer(async (req, res) => {
    const pathname = decodeURIComponent(new URL(req.url, "http://x").pathname);
    let file = path.join(dir, pathname);
    if (!file.startsWith(dir)) return res.writeHead(403).end();
    const stat = await fs.stat(file).catch(() => null);
    if (!stat || stat.isDirectory()) file = stat?.isDirectory() && (await fs.stat(path.join(file, "index.html")).catch(() => null)) ? path.join(file, "index.html") : path.join(dir, "index.html");
    const body = await fs.readFile(file);
    const type = TYPES[path.extname(file)] ?? "application/octet-stream";
    const headers = { "Content-Type": type };
    if (type === "text/html") headers["Content-Security-Policy"] = policyFor(body.toString("utf8"));
    res.writeHead(200, headers).end(body);
  });
  await new Promise((r) => server.listen(port, "127.0.0.1", r));
  return { url: `http://127.0.0.1:${server.address().port}`, close: () => server.close() };
}
