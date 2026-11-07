import type { Book } from "./api";

/** Where a book opens: EPUBs in the reader, comics and PDFs in the manga reader. */
export function readHref(book: Pick<Book, "id" | "format">): string {
  const id = encodeURIComponent(book.id);
  return book.format === "epub" ? `/read?id=${id}` : `/manga?id=${id}`;
}

/** The primary language subtag: "ja-JP" is "ja". */
export function primaryLanguage(language: string): string {
  return (language.split("-")[0] || "").toLowerCase();
}
