import { api, bookUrl } from "$lib/api";
import { openPdf, renderPage, pageText, canvasBase64 } from "./pdf";
import { ensureOcrModel } from "./ocrModel";

/**
 * Reads scanned PDFs in the background after they're added (Settings → OCR),
 * one page at a time with pauses, so lookups are ready when you open them.
 * Results are kept by the backend, so a page is never read twice.
 */
const queue: string[] = [];
let running = false;

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

export function queuePdfOcr(bookId: string) {
  if (!queue.includes(bookId)) queue.push(bookId);
  void run();
}

async function run() {
  if (running) return;
  running = true;
  try {
    while (queue.length) {
      // No model (the download failed): nothing more can be read this time.
      if ((await readPdf(queue.shift()!)) === "no-model") queue.length = 0;
    }
  } finally {
    running = false;
  }
}

let modelReady = false;

/** Reads a PDF's scanned pages; a PDF with a text layer needs nothing (and no OCR model). */
async function readPdf(bookId: string): Promise<"done" | "no-model"> {
  const task = await openPdf(bookUrl(bookId, "_gromit/file")).catch(() => null);
  if (!task) return "done";
  try {
    const doc = await task.promise;
    const canvas = document.createElement("canvas");
    let withText = 0;
    for (let n = 0; n < doc.numPages; n++) {
      const { page, viewport } = await renderPage(doc, n, 1600, canvas);
      if (await pageText(page, viewport)) {
        // A PDF whose first pages carry text has a text layer: nothing to read.
        if (++withText >= 3 && n < 5) return "done";
        continue;
      }
      // The first scanned page downloads the OCR model.
      modelReady ||= await ensureOcrModel().catch(() => false);
      if (!modelReady) return "no-model";
      await api.ocrImage(bookId, n, canvasBase64(canvas)).catch(() => {});
      await sleep(250);
    }
  } finally {
    task.destroy();
  }
  return "done";
}
