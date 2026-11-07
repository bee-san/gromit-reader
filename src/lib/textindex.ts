/**
 * Positions inside a chapter, as a count of characters from its start.
 *
 * A page number depends on the window size, font size and furigana, but a
 * character count does not, so it is what the reader saves: your place in a
 * book, notes and bookmarks. The count takes every character of every text
 * node in document order except furigana (rt, rp), and counts UTF-16 code
 * units, as DOM offsets do. It is only ever compared with counts made the
 * same way from the same chapter.
 */

export interface TextPoint {
  node: Text;
  offset: number;
}

export class TextIndex {
  readonly nodes: Text[] = [];
  /** starts[i] is the count before nodes[i]. */
  readonly starts: number[] = [];
  readonly total: number;
  private readonly positions = new Map<Node, number>();

  constructor(readonly root: Node) {
    const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT, {
      acceptNode: (node) =>
        node.parentElement?.closest("rt, rp") ? NodeFilter.FILTER_REJECT : NodeFilter.FILTER_ACCEPT,
    });
    let total = 0;
    for (let node = walker.nextNode() as Text | null; node; node = walker.nextNode() as Text | null) {
      if (node.length === 0) continue;
      this.positions.set(node, this.nodes.length);
      this.nodes.push(node);
      this.starts.push(total);
      total += node.length;
    }
    this.total = total;
  }

  /** The position of a text node in `nodes`, or -1. */
  nodeIndex(node: Node): number {
    return this.positions.get(node) ?? -1;
  }

  /** The point `chars` characters in, at the start of a node rather than the end of the one before. */
  pointAt(chars: number): TextPoint | null {
    if (this.nodes.length === 0) return null;
    const c = Math.max(0, Math.min(chars, this.total));
    // The last node starting at or before c.
    let lo = 0;
    let hi = this.nodes.length - 1;
    while (lo < hi) {
      const mid = (lo + hi + 1) >> 1;
      if (this.starts[mid] <= c) lo = mid;
      else hi = mid - 1;
    }
    const node = this.nodes[lo];
    return { node, offset: Math.min(c - this.starts[lo], node.length) };
  }

  /** The count at a DOM point, such as a caret or a selection boundary. */
  offsetOf(container: Node, offset: number): number {
    const at = this.positions.get(container);
    if (at !== undefined) return this.starts[at] + Math.min(offset, this.nodes[at].length);
    // An element boundary, or text inside furigana: the count at the first indexed text after the point.
    const point = document.createRange();
    point.setStart(container, offset);
    let lo = 0;
    let hi = this.nodes.length;
    while (lo < hi) {
      const mid = (lo + hi) >> 1;
      if (point.comparePoint(this.nodes[mid], 0) < 0) lo = mid + 1;
      else hi = mid;
    }
    return lo < this.nodes.length ? this.starts[lo] : this.total;
  }

  /** The text between two counts. */
  slice(from: number, to: number): string {
    const start = Math.max(0, from);
    const end = Math.min(to, this.total);
    if (end <= start) return "";
    const first = this.pointAt(start);
    if (!first) return "";
    let i = this.positions.get(first.node) ?? 0;
    let out = "";
    let at = start;
    while (i < this.nodes.length && at < end) {
      const node = this.nodes[i];
      const from = at - this.starts[i];
      const take = Math.min(node.length - from, end - at);
      out += node.data.slice(from, from + take);
      at += take;
      i++;
    }
    return out;
  }
}
