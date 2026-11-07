/**
 * How Gromit Reader counts characters read: everything except punctuation,
 * symbols and spaces. GameSentenceMiner and Tidepool count the same way
 * (Tidepool's gsm_chars strips \p{P}, \p{S} and \p{Z}), so their numbers agree.
 * Furigana is never part of the text counted.
 */
const NOT_COUNTED = /[\p{P}\p{S}\p{Z}\s]/gu;

export function countChars(text: string): number {
  let n = 0;
  for (const _ of text.replace(NOT_COUNTED, "")) n++;
  return n;
}

/** Words, for languages written with spaces: runs of letters or digits. */
export function countWords(text: string): number {
  return text.match(/[\p{L}\p{N}][\p{L}\p{N}'’-]*/gu)?.filter((w) => /[\p{Script=Latin}\p{Script=Cyrillic}\p{Script=Greek}\p{N}]/u.test(w)).length ?? 0;
}
