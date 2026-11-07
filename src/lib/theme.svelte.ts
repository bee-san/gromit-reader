/**
 * The app's look:
 * - "teatime": a cosy British parlour (teatime.css, Parlour.svelte).
 * - "aero": Frutiger Aero sky and glass (aero.css, Sky.svelte).
 *
 * It's the "ui.theme" setting. This computer also remembers the last one in
 * localStorage, so the first paint, before settings load from the backend,
 * already has the right look. The stylesheets key off <html data-theme>.
 */

export type Theme = "teatime" | "aero";

const KEY = "gromit-theme";

function remembered(): Theme {
  try {
    return localStorage.getItem(KEY) === "aero" ? "aero" : "teatime";
  } catch {
    return "teatime";
  }
}

export const theme = $state<{ current: Theme }>({ current: remembered() });

document.documentElement.dataset.theme = theme.current;

/** Shows a theme and remembers it on this computer. */
export function applyTheme(next: Theme) {
  theme.current = next;
  document.documentElement.dataset.theme = next;
  try {
    localStorage.setItem(KEY, next);
  } catch {
    // Not remembered here; the setting still has it.
  }
}
