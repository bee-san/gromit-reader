/**
 * How a volume's pages fall when it lies open: the cover on its own, then
 * two pages at a time. A wide page (two pages scanned as one image) is on
 * its own, and so is a page whose partner would be one.
 *
 * `shift` pairs the pages one later (the first two together), for scans
 * whose pairs come out wrong: no cover, or an extra page at the front.
 * With `two` false, every page is on its own.
 */
export function spreadsOf(count: number, wide: (page: number) => boolean, two: boolean, shift: boolean): number[][] {
  if (!two) return Array.from({ length: count }, (_, n) => [n]);
  const out: number[][] = [];
  let n = 0;
  if (count > 0 && !shift) out.push([n++]);
  while (n < count) {
    if (!wide(n) && n + 1 < count && !wide(n + 1)) {
      out.push([n, n + 1]);
      n += 2;
    } else out.push([n++]);
  }
  return out;
}

/** Whether a page [width, height] is wider than tall: two pages in one image. */
export const isWide = (size: [number, number] | undefined) => !!size && size[1] > 0 && size[0] > size[1];
