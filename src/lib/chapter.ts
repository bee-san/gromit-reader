import { bookUrl } from "./api";

/**
 * Loads one chapter (spine item) of a book and makes it safe to put in the
 * reader page: no scripts, no event handlers, no outside URLs, and the book's
 * own stylesheets left out so our reader styles decide the layout.
 *
 * The text goes straight into the main document, not an iframe, so
 * Hachidori's content script sees it like any other page.
 */

const DROP = new Set([
  "script", "style", "link", "meta", "title", "base", "iframe", "frame", "frameset", "object", "embed",
  "applet", "form", "input", "button", "textarea", "select", "option", "noscript", "template", "audio",
  "video", "source", "track", "canvas", "dialog", "foreignobject", "use",
]);
const XLINK = "http://www.w3.org/1999/xlink";

function dirOf(path: string): string {
  const i = path.lastIndexOf("/");
  return i < 0 ? "" : path.slice(0, i + 1);
}

/** Resolves an href found in `fromPath` to a path inside the EPUB, or null if it points outside the book. */
export function resolveInBook(fromPath: string, href: string): string | null {
  const trimmed = href.trim();
  if (!trimmed || trimmed.startsWith("#") || /^[a-z][a-z0-9+.-]*:/i.test(trimmed)) return null;
  try {
    const base = "http://book/" + dirOf(fromPath).split("/").map(encodeURIComponent).join("/");
    return decodeURIComponent(new URL(trimmed, base).pathname.slice(1));
  } catch {
    return null;
  }
}

function clean(root: Element, bookId: string, path: string) {
  for (const el of Array.from(root.querySelectorAll("*"))) {
    const name = el.localName.toLowerCase();
    if (DROP.has(name)) {
      el.remove();
      continue;
    }
    for (const attr of Array.from(el.attributes)) {
      const n = attr.name.toLowerCase();
      if (n.startsWith("on") || n === "style" || n === "srcset") {
        el.removeAttributeNode(attr);
      }
    }
    if (name === "img") {
      const src = el.getAttribute("src") ?? "";
      el.removeAttribute("src");
      if (src.startsWith("data:image/")) el.setAttribute("src", src);
      else {
        const target = resolveInBook(path, src);
        if (target) el.setAttribute("src", bookUrl(bookId, target));
      }
    } else if (name === "image") {
      const href = el.getAttributeNS(XLINK, "href") ?? el.getAttribute("href") ?? "";
      el.removeAttributeNS(XLINK, "href");
      el.removeAttribute("href");
      const target = resolveInBook(path, href);
      if (target) el.setAttribute("href", bookUrl(bookId, target));
    } else if (name === "a") {
      const href = el.getAttribute("href") ?? "";
      el.removeAttribute("href");
      const target = resolveInBook(path, href);
      if (target) el.setAttribute("data-book-href", target);
    }
  }
}

/**
 * Marks the elements that hold nothing but one picture (an illustration page,
 * a colour plate) with data-figure, so the reader can give big ones a page of
 * their own. A picture with text beside it, such as a gaiji character image
 * inside a sentence, is left alone.
 */
function markFigures(root: Element) {
  for (const picture of Array.from(root.querySelectorAll("img, svg"))) {
    if (picture.parentElement?.closest("svg")) continue;
    let holder: Element = picture;
    // Climb while the parent holds only this picture and whitespace.
    while (
      holder.parentElement &&
      holder.parentElement !== root &&
      holder.parentElement.querySelectorAll("img, svg").length === 1 &&
      !(holder.parentElement.textContent ?? "").trim()
    ) {
      holder = holder.parentElement;
    }
    const alone = holder !== picture || !(picture.parentElement?.textContent ?? "").trim();
    if (alone) holder.setAttribute("data-figure", "");
  }
}

export interface Chapter {
  fragment: DocumentFragment;
}

export async function loadChapter(bookId: string, path: string): Promise<Chapter> {
  const response = await fetch(bookUrl(bookId, path));
  if (!response.ok) throw new Error(await response.text());
  const source = await response.text();
  let doc = new DOMParser().parseFromString(source, "application/xhtml+xml");
  if (doc.querySelector("parsererror") || !doc.body) {
    doc = new DOMParser().parseFromString(source, "text/html");
  }
  const body = doc.body ?? doc.documentElement;
  clean(body, bookId, path);
  markFigures(body);
  const fragment = document.createDocumentFragment();
  for (const node of Array.from(body.childNodes)) fragment.append(document.importNode(node, true));
  return { fragment };
}
