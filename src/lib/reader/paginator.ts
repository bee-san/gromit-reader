import { TextIndex } from "$lib/textindex";

/**
 * Splits a chapter into pages. The chapter is one CSS multi-column flow whose
 * columns are exactly one page. In vertical text (縦書き) the columns stack
 * downwards and lines fill each page right to left; in horizontal text the
 * columns run left to right. Either way pages break between lines, and a page
 * is shown by scrolling the flow to it. GAP is the space between pages in that
 * flow; it is never on screen.
 *
 * Positions are character counts from a TextIndex (see textindex.ts), so a
 * place survives a change of window size, font size or furigana.
 */
export const GAP = 96;

/**
 * A place in the chapter: the first character on the page. A page with no
 * text (an illustration) is "the page just before" the next character; the
 * fraction of the chapter places pages in a chapter with no text at all.
 */
export interface Anchor {
  chars: number;
  before?: boolean;
  fraction?: number;
}

export class Paginator {
  index: TextIndex | null = null;
  pages = 1;
  vertical = true;
  private pageSize = 1;
  private startCache = new Map<number, number>();

  constructor(
    private readonly flow: HTMLElement,
    private readonly content: HTMLElement,
  ) {}

  /** Call after the chapter's content changes. */
  reindex() {
    this.index = new TextIndex(this.content);
    this.startCache.clear();
  }

  /**
   * Gives each big picture that stands alone (marked data-figure by chapter.ts)
   * a page of its own, centred. Call once the chapter's images have loaded.
   */
  markFigures() {
    for (const holder of Array.from(this.content.querySelectorAll("[data-figure]"))) {
      const picture = holder.matches("img, svg") ? holder : holder.querySelector("img, svg");
      const big =
        picture instanceof SVGElement ||
        (picture instanceof HTMLImageElement && Math.max(picture.naturalWidth, picture.naturalHeight) >= 400);
      holder.classList.toggle("figure", big);
    }
  }

  /**
   * Measures the pages. Call after anything that changes the layout, including
   * a change in the size of the flow's container (the flow's own size is set
   * here, so watch the container).
   */
  layout() {
    const flow = this.flow;
    // Size the flow to whole pixels. Page offsets are multiples of the page
    // size, so a fractional size (full screen's percentage margins, display
    // scaling) would drift a little further on every page, and a big picture
    // sized to the page would spill into the next column.
    flow.style.width = "";
    flow.style.height = "";
    const box = flow.getBoundingClientRect();
    const w = Math.max(1, Math.floor(box.width));
    const h = Math.max(1, Math.floor(box.height));
    flow.style.width = `${w}px`;
    flow.style.height = `${h}px`;
    this.pageSize = this.vertical ? h : w;
    flow.style.setProperty("--page-w", `${w}px`);
    flow.style.setProperty("--page-h", `${h}px`);
    // A page's size across the lines: its width in vertical text, its height in horizontal.
    flow.style.setProperty("--page-block", `${this.vertical ? w : h}px`);
    flow.style.columnWidth = `${this.pageSize}px`;
    flow.style.columnGap = `${GAP}px`;
    const total = this.vertical ? flow.scrollHeight : flow.scrollWidth;
    this.pages = Math.max(1, Math.round((total + GAP) / (this.pageSize + GAP)));
    this.startCache.clear();
  }

  show(page: number) {
    const offset = page * (this.pageSize + GAP);
    this.flow.scrollTo({ top: this.vertical ? offset : 0, left: this.vertical ? 0 : offset, behavior: "instant" });
  }

  /** The on-screen box of one character, if it has one (collapsed whitespace has none). */
  private boxOf(chars: number, range: Range): DOMRect | null {
    const point = this.index?.pointAt(chars);
    if (!point || point.offset >= point.node.length) return null;
    range.setStart(point.node, point.offset);
    range.setEnd(point.node, point.offset + 1);
    const rect = range.getClientRects()[0];
    return rect && (rect.width > 0 || rect.height > 0) ? rect : null;
  }

  /**
   * The on-screen box of the character `chars` in, or of the next character
   * that has one; past the last one (trailing whitespace at the end of a
   * chapter), the box of the last character that has one.
   */
  private rectAt(chars: number): DOMRect | null {
    const index = this.index;
    if (!index) return null;
    const range = document.createRange();
    const blank = (c: number) => /^\s*$/.test(index.pointAt(c)?.node.data ?? "");
    let c = Math.max(0, chars);
    for (let tries = 0; tries < 64 && c < index.total; tries++) {
      if (blank(c)) {
        // A whitespace-only node: skip to the next node.
        const i = index.nodeIndex(index.pointAt(c)!.node);
        c = i + 1 < index.nodes.length ? index.starts[i + 1] : index.total;
        continue;
      }
      const rect = this.boxOf(c, range);
      if (rect) return rect;
      c++;
    }
    c = Math.min(chars, index.total) - 1;
    for (let tries = 0; tries < 256 && c >= 0; tries++) {
      if (blank(c)) {
        // Back to the end of the previous node.
        c = index.starts[index.nodeIndex(index.pointAt(c)!.node)] - 1;
        continue;
      }
      const rect = this.boxOf(c, range);
      if (rect) return rect;
      c--;
    }
    return null;
  }

  /** The page a character is on. */
  pageOfChar(chars: number): number {
    const rect = this.rectAt(chars);
    if (!rect) return 0;
    const box = this.flow.getBoundingClientRect();
    const along = this.vertical
      ? (rect.top + rect.bottom) / 2 - box.top + this.flow.scrollTop
      : (rect.left + rect.right) / 2 - box.left + this.flow.scrollLeft;
    return Math.min(this.pages - 1, Math.max(0, Math.floor(along / (this.pageSize + GAP))));
  }

  /** The count before the first character on a page; for a page with no text, the next page's. */
  startOfPage(page: number): number {
    const total = this.index?.total ?? 0;
    if (page <= 0) return 0;
    if (page >= this.pages) return total;
    const cached = this.startCache.get(page);
    if (cached !== undefined) return cached;
    let lo = 0;
    let hi = total;
    while (lo < hi) {
      const mid = (lo + hi) >> 1;
      if (this.pageOfChar(mid) >= page) hi = mid;
      else lo = mid + 1;
    }
    this.startCache.set(page, lo);
    return lo;
  }

  /** The text on a page, without furigana. */
  textOf(page: number): string {
    return this.index?.slice(this.startOfPage(page), this.startOfPage(page + 1)) ?? "";
  }

  /** Whether a page has no text on it. */
  isEmpty(page: number): boolean {
    return this.startOfPage(page) === this.startOfPage(page + 1);
  }

  anchorOf(page: number): Anchor {
    return {
      chars: this.startOfPage(page),
      before: this.isEmpty(page),
      fraction: this.pages > 1 ? page / this.pages : 0,
    };
  }

  /** The page an anchor is on now. */
  pageOf(anchor: Anchor): number {
    const total = this.index?.total ?? 0;
    if (total === 0) {
      return Math.min(this.pages - 1, Math.max(0, Math.round((anchor.fraction ?? 0) * this.pages)));
    }
    if (anchor.before && anchor.chars >= total) return this.pages - 1;
    const page = this.pageOfChar(anchor.chars);
    if (anchor.before && page > 0 && this.isEmpty(page - 1)) return page - 1;
    return page;
  }
}
