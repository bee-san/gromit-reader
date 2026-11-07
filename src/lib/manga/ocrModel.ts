import { api, type OcrStatus } from "$lib/api";

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

/**
 * Makes sure the OCR model (PP-OCRv6 manga, 23 MB from Hugging Face) is on
 * this PC: starts downloading it if it isn't, and waits. `onStatus` hears
 * about the progress. False if the download failed or `stop()` said to give up.
 */
export async function ensureOcrModel(onStatus?: (s: OcrStatus) => void, stop?: () => boolean): Promise<boolean> {
  let status = await api.ocrStatus();
  if (status.available) return true;
  status = await api.ocrDownload();
  for (;;) {
    onStatus?.(status);
    if (status.available) return true;
    if (!status.download.running && status.download.error) return false;
    if (stop?.()) return false;
    await sleep(700);
    status = await api.ocrStatus();
  }
}

/** "34%" of the download, for chips and Settings. */
export function downloadPercent(s: OcrStatus): number {
  return s.download.total ? Math.floor((s.download.done / s.download.total) * 100) : 0;
}
