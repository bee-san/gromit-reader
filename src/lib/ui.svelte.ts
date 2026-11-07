import { getCurrentWindow } from "@tauri-apps/api/window";
import { settings } from "./settings.svelte";

/** App-wide UI state shared by the title bar and the pages. */
export const ui = $state({
  /** The open book's title, shown in the title bar. */
  title: "",
  /** Full-screen reading: the title bar and reader chrome are hidden. */
  focus: false,
  /** The title bar's search text, which the Library and Highlights filter by. */
  search: "",
  /**
   * Books opened from Explorer while Gromit was already running (the layout
   * hears them on any screen); the Library imports and opens them.
   */
  openFiles: [] as string[],
});

/**
 * Shows the book in our title bar and in the real window title, which is what
 * Tidepool and the taskbar see: "吾輩は猫である — Gromit Reader". Settings →
 * Tidepool can keep the window title plain.
 */
export function setDocumentTitle(title: string) {
  ui.title = title;
  const named = title && settings["tidepool.windowTitle"];
  getCurrentWindow()
    .setTitle(named ? `${title} — Gromit Reader` : "Gromit Reader")
    .catch((e) => console.error("setTitle", e));
}
