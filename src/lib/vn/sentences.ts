import type { TextIndex } from "$lib/textindex";

/** A sentence as TextIndex offsets into its chapter, so VN mode and the reader share positions. */
export interface Sentence {
  start: number;
  end: number;
}

const BLOCKS = "p,div,h1,h2,h3,h4,h5,h6,li,blockquote,dd,dt,figcaption,td,th,section,article";
const TERMINAL = /[。！？!?…‼⁉]/;
const CLOSER = /[」』）)\]】〉》"'”’〙〗]/;

/**
 * Splits a chapter into sentences: after 。！？ (with any closing brackets
 * that follow), and wherever a paragraph ends. Furigana isn't part of the
 * index, so it never splits anything.
 */
export function splitSentences(index: TextIndex): Sentence[] {
  const out: Sentence[] = [];
  let start = -1;
  let lastBlock: Element | null | undefined;
  const flush = (end: number) => {
    if (start >= 0 && end > start) out.push({ start, end });
    start = -1;
  };
  index.nodes.forEach((node, i) => {
    const base = index.starts[i];
    const block = node.parentElement?.closest(BLOCKS) ?? null;
    if (lastBlock !== undefined && block !== lastBlock) flush(base);
    lastBlock = block;
    const text = node.data;
    for (let j = 0; j < text.length; j++) {
      const ch = text[j];
      if (start < 0) {
        if (/\s/.test(ch)) continue;
        start = base + j;
      }
      if (TERMINAL.test(ch)) {
        let k = j + 1;
        while (k < text.length && (TERMINAL.test(text[k]) || CLOSER.test(text[k]))) k++;
        flush(base + k);
        j = k - 1;
      }
    }
  });
  flush(index.total);
  return out;
}

/** A sentence's markup (ruby included), cloned out of the chapter. */
export function sentenceFragment(index: TextIndex, s: Sentence): DocumentFragment {
  const a = index.pointAt(s.start);
  const b = index.pointAt(s.end);
  if (!a || !b) return document.createDocumentFragment();
  const range = document.createRange();
  range.setStart(a.node, a.offset);
  range.setEnd(b.node, b.offset);
  const fragment = range.cloneContents();
  // Pictures belong to the background, not the text box.
  fragment.querySelectorAll("img, svg").forEach((el) => el.remove());
  return fragment;
}
