import { getCurrentWindow } from "@tauri-apps/api/window";

/** App-wide UI state shared by the title bar and the pages. */
export const ui = $state({
  /** The open book's title, shown in the title bar. */
  title: "",
  /** Full-screen reading: the title bar and reader chrome are hidden. */
  focus: false,
});

/**
 * Shows the book in our title bar and in the real window title, which is what
 * Tidepool and the taskbar see: "吾輩は猫である — Gromit Reader".
 */
export function setDocumentTitle(title: string) {
  ui.title = title;
  getCurrentWindow()
    .setTitle(title ? `${title} — Gromit Reader` : "Gromit Reader")
    .catch((e) => console.error("setTitle", e));
}
