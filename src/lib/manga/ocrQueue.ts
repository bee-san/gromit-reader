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
    // The first scan added downloads the OCR model.
    if (!(await ensureOcrModel().catch(() => false))) {
      queue.length = 0;
      return;
    }
    while (queue.length) await readPdf(queue.shift()!);
  } finally {
    running = false;
  }
}

async function readPdf(bookId: string) {
  const task = await openPdf(bookUrl(bookId, "_gromit/file")).catch(() => null);
  if (!task) return;
  try {
    const doc = await task.promise;
    const canvas = document.createElement("canvas");
    let withText = 0;
    for (let n = 0; n < doc.numPages; n++) {
      const { page, viewport } = await renderPage(doc, n, 1600, canvas);
      if (await pageText(page, viewport)) {
        // A PDF whose first pages carry text has a text layer: nothing to read.
        if (++withText >= 3 && n < 5) return;
        continue;
      }
      await api.ocrImage(bookId, n, canvasBase64(canvas)).catch(() => {});
      await sleep(250);
    }
  } finally {
    task.destroy();
  }
}
