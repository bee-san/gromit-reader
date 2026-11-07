import * as pdfjs from "pdfjs-dist";
import workerUrl from "pdfjs-dist/build/pdf.worker.min.mjs?url";
import type { TextLine, TextPage } from "$lib/api";

pdfjs.GlobalWorkerOptions.workerSrc = workerUrl;

export type PdfDocument = pdfjs.PDFDocumentProxy;

const CHUNK = 256 * 1024;
/** Copied into static/ by scripts/copy-pdfjs-assets.mjs. */
const ASSETS = {
  cMapUrl: "/pdfjs/cmaps/",
  cMapPacked: true,
  standardFontDataUrl: "/pdfjs/standard_fonts/",
  wasmUrl: "/pdfjs/wasm/",
  iccUrl: "/pdfjs/iccs/",
  // The app's CSP allows no eval; PDF.js then draws glyphs without compiling them.
  isEvalSupported: false,
};

/**
 * Starts loading a PDF a piece at a time, through byte ranges, so a 100 MB
 * scan opens without reading it all; `.promise` is the document,
 * `.destroy()` lets it go.
 */
export async function openPdf(url: string): Promise<pdfjs.PDFDocumentLoadingTask> {
  const first = await fetch(url, { headers: { Range: `bytes=0-${CHUNK - 1}` } });
  const total = Number(first.headers.get("Content-Range")?.split("/")[1] ?? 0);
  if (first.status !== 206 || !total) return pdfjs.getDocument({ url, ...ASSETS });
  const transport = new pdfjs.PDFDataRangeTransport(total, new Uint8Array(await first.arrayBuffer()));
  transport.requestDataRange = (begin: number, end: number) => {
    fetch(url, { headers: { Range: `bytes=${begin}-${end - 1}` } })
      .then((r) => r.arrayBuffer())
      .then((buffer) => transport.onDataRange(begin, new Uint8Array(buffer)))
      .catch((e) => console.error("pdf range:", e));
  };
  return pdfjs.getDocument({ range: transport, rangeChunkSize: CHUNK, disableAutoFetch: true, disableStream: true, ...ASSETS });
}

/** The scale that renders a page `targetWidth` pixels wide. */
async function scaleFor(page: pdfjs.PDFPageProxy, targetWidth: number): Promise<number> {
  return targetWidth / page.getViewport({ scale: 1 }).width;
}

/** Thrown by renderPage when a later render into the same canvas replaced it. */
export class Superseded extends Error {
  constructor() {
    super("replaced by a later page");
  }
}

/** Each canvas's newest render: PDF.js refuses two renders into one canvas at once. */
const renders = new WeakMap<HTMLCanvasElement, { seq: number; task?: pdfjs.RenderTask }>();

/**
 * Renders a page (0-based) into a canvas about `targetWidth` pixels wide. A
 * render still running in that canvas (quick page turns) is cancelled, and
 * this one throws Superseded if a later one starts before it does.
 */
export async function renderPage(doc: PdfDocument, index: number, targetWidth: number, canvas: HTMLCanvasElement) {
  const state = renders.get(canvas) ?? { seq: 0 };
  renders.set(canvas, state);
  const seq = ++state.seq;
  state.task?.cancel();
  const page = await doc.getPage(index + 1);
  // The cancelled render lets go of the canvas once its promise settles.
  await state.task?.promise.catch(() => {});
  if (state.seq !== seq) throw new Superseded();
  const viewport = page.getViewport({ scale: await scaleFor(page, targetWidth) });
  canvas.width = Math.round(viewport.width);
  canvas.height = Math.round(viewport.height);
  const task = page.render({ canvas, viewport });
  state.task = task;
  try {
    await task.promise;
  } finally {
    if (state.task === task) state.task = undefined;
  }
  return { page, viewport };
}

/**
 * The PDF's own text on a page, as lines in the rendered page's pixels; null
 * when the page has none (a scan), which then needs OCR.
 */
export async function pageText(page: pdfjs.PDFPageProxy, viewport: pdfjs.PageViewport): Promise<TextPage | null> {
  const content = await page.getTextContent();
  const lines: TextLine[] = [];
  let block = 0;
  for (const item of content.items) {
    if (!("str" in item) || !item.str.trim()) continue;
    const vertical = !!content.styles[item.fontName]?.vertical;
    const tx = pdfjs.Util.transform(viewport.transform, item.transform);
    const size = Math.hypot(tx[2], tx[3]);
    const length = (vertical ? item.height : item.width) * viewport.scale;
    const bbox: [number, number, number, number] = vertical
      ? [tx[4] - size / 2, tx[5], size, length]
      : [tx[4], tx[5] - size, length, size];
    lines.push({ text: item.str, vertical, bbox, block: block++ });
  }
  const text = lines.map((l) => l.text).join("");
  if (text.replace(/\s/g, "").length < 4) return null;
  return { width: Math.round(viewport.width), height: Math.round(viewport.height), lines };
}

/** A canvas's picture as base64 PNG (for OCR and for Anki). */
export function canvasBase64(canvas: HTMLCanvasElement): string {
  return canvas.toDataURL("image/png").replace(/^data:image\/png;base64,/, "");
}
