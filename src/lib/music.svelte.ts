import { api, localUrl } from "./api";
import { settings } from "./settings.svelte";

/** A stable number for a string, so a book gets the same track each time. */
export function hash(text: string): number {
  let h = 0;
  for (const ch of text) h = (h * 31 + ch.charCodeAt(0)) >>> 0;
  return h;
}

/** A track's name: its file name, without the extension. */
export function trackName(path: string): string {
  return (path.split(/[\\/]/).pop() ?? path).replace(/\.[^.]+$/, "");
}

/**
 * Music from the folder chosen in Settings, while a book is open (VN mode and
 * manga). Each book has its own track, which loops; a track picked for a book
 * is remembered for it.
 */
export class Music {
  tracks = $state<string[]>([]);
  track = $state(0);
  playing = $state(false);
  #volume = $state(60);
  #audio: HTMLAudioElement | null = null;
  #book = "";
  #disposed = false;

  get name(): string {
    return this.tracks.length ? trackName(this.tracks[this.track]) : "";
  }

  get volume(): number {
    return this.#volume;
  }

  set volume(v: number) {
    this.#volume = v;
    if (this.#audio) this.#audio.volume = v / 100;
  }

  /** Finds the music for a book and starts its track. Call after loadSettings(). */
  async load(bookId: string) {
    this.#book = bookId;
    const folder = settings["vn.musicFolder"];
    const tracks = folder ? await api.listFolder(folder, "audio").catch(() => [] as string[]) : [];
    if (this.#disposed || !tracks.length) return;
    // Saved under vn.track.<book> since VN mode had music first; the key is the book's, whatever the mode.
    const saved = (await api.getSettings().catch(() => ({}) as Record<string, unknown>))[`vn.track.${bookId}`];
    if (this.#disposed) return;
    this.tracks = tracks;
    this.track = typeof saved === "number" && saved < tracks.length ? saved : hash(bookId) % tracks.length;
    const audio = new Audio();
    audio.loop = true;
    audio.volume = this.#volume / 100;
    audio.onplay = () => (this.playing = true);
    audio.onpause = () => (this.playing = false);
    this.#audio = audio;
    this.#start();
  }

  /** Plays track `n` (wrapping round), and remembers it for this book. */
  setTrack(n: number) {
    if (!this.tracks.length) return;
    this.track = (n + this.tracks.length) % this.tracks.length;
    api.setSetting(`vn.track.${this.#book}`, this.track).catch(() => {});
    this.#start();
  }

  toggle() {
    const audio = this.#audio;
    if (!audio) return;
    if (audio.paused) audio.play().catch(() => {});
    else audio.pause();
  }

  /** Stops the music for good: the page is closing. */
  dispose() {
    this.#disposed = true;
    if (!this.#audio) return;
    this.#audio.pause();
    this.#audio.removeAttribute("src");
    this.#audio.load();
    this.#audio = null;
  }

  #start() {
    const audio = this.#audio;
    if (!audio) return;
    audio.src = localUrl(this.tracks[this.track]);
    audio.play().catch(() => (this.playing = false));
  }
}
