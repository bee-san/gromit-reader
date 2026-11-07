/**
 * KOReader xpointers, the reading positions KOReader sync and Matcha send:
 *   /body/DocFragment[3]/body/div[2]/p[4]/text()[1].17
 * DocFragment[N] is spine item N − 1; the steps after its /body name element
 * children by tag and 1-based position among same-tag siblings; text()[k] is
 * the k-th text node child; the number after the dot counts code points.
 *
 * chapter.ts removes elements such as scripts and styles but never merges
 * text nodes or reorders anything, so a path through the cleaned chapter is
 * the same path through the original XHTML.
 */

export interface XPoint {
  chapter: number;
  node: Text;
  /** UTF-16 offset in the node, as DOM ranges use. */
  offset: number;
}

function sameTagIndex(el: Element): number {
  let n = 1;
  for (let s = el.previousElementSibling; s; s = s.previousElementSibling) if (s.localName === el.localName) n++;
  return n;
}

function textIndex(node: Text): number {
  let n = 1;
  for (let s = node.previousSibling; s; s = s.previousSibling) if (s.nodeType === Node.TEXT_NODE) n++;
  return n;
}

/** The xpointer for a point in a chapter whose body's children are in `root`. */
export function toXPointer(root: Element, chapter: number, node: Text, offset: number): string {
  const steps: string[] = [];
  for (let el = node.parentElement; el && el !== root; el = el.parentElement) {
    steps.unshift(`${el.localName}[${sameTagIndex(el)}]`);
  }
  const codePoints = [...node.data.slice(0, offset)].length;
  const path = steps.length ? `/${steps.join("/")}` : "";
  return `/body/DocFragment[${chapter + 1}]/body${path}/text()[${textIndex(node)}].${codePoints}`;
}

/** The spine index an xpointer points into, or null if it isn't one. */
export function xpointerChapter(xp: string): number | null {
  const m = /^\/body\/DocFragment\[(\d+)\]/.exec(xp);
  return m ? Number(m[1]) - 1 : null;
}

/** Resolves an xpointer inside a loaded chapter, or null when its path doesn't fit. */
export function fromXPointer(root: Element, xp: string): { node: Text; offset: number } | null {
  const m = /^\/body\/DocFragment\[\d+\](?:\/body)?((?:\/[A-Za-z][\w:-]*(?:\[\d+\])?)*?)(?:\/text\(\)(?:\[(\d+)\])?)?(?:\.(\d+))?$/.exec(xp);
  if (!m) return null;
  let el: Element = root;
  for (const step of m[1].split("/").filter(Boolean)) {
    const s = /^([A-Za-z][\w:-]*?)(?:\[(\d+)\])?$/.exec(step);
    if (!s) return null;
    const tag = s[1].toLowerCase().replace(/^.*:/, "");
    const want = Number(s[2] ?? 1);
    let found: Element | null = null;
    let n = 0;
    for (const child of Array.from(el.children)) {
      if (child.localName.toLowerCase() === tag && ++n === want) {
        found = child;
        break;
      }
    }
    if (!found) return null;
    el = found;
  }
  const want = Number(m[2] ?? 1);
  let text: Text | null = null;
  let n = 0;
  for (const child of Array.from(el.childNodes)) {
    if (child.nodeType === Node.TEXT_NODE && ++n === want) {
      text = child as Text;
      break;
    }
  }
  if (!text) {
    // A path to an element (no text step): its first text inside.
    const walker = document.createTreeWalker(el, NodeFilter.SHOW_TEXT);
    text = walker.nextNode() as Text | null;
    if (!text) return null;
  }
  // Code points to UTF-16 units.
  const cps = Number(m[3] ?? 0);
  let offset = 0;
  let seen = 0;
  for (const ch of text.data) {
    if (seen >= cps) break;
    offset += ch.length;
    seen++;
  }
  return { node: text, offset };
}
