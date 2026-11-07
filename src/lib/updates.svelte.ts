import { getVersion } from "@tauri-apps/api/app";
import { relaunch } from "@tauri-apps/plugin-process";
import { check, type Update } from "@tauri-apps/plugin-updater";

/**
 * Updates from GitHub Releases (the updater plugin's endpoint in
 * tauri.conf.json): the release's latest.json names the newest version, and
 * its installer is checked against Gromit's public key before it runs.
 */
export const updates = $state({
  /** This version. */
  current: "",
  /** A newer version, ready to install. */
  available: null as null | { version: string; notes: string },
  checking: false,
  installing: false,
  /** Download progress, 0–1. */
  progress: 0,
  error: "",
  /** When the last check finished (Unix ms), 0 for never. */
  checkedAt: 0,
  /** "Later" on the banner. */
  dismissed: false,
});

let pending: Update | null = null;

/** Fills in this version, for Settings. */
export async function loadVersion(): Promise<void> {
  updates.current ||= (await getVersion().catch(() => "")) ?? "";
}

export async function checkForUpdates(): Promise<void> {
  if (updates.checking || updates.installing) return;
  updates.checking = true;
  updates.error = "";
  try {
    updates.current ||= (await getVersion()) ?? "";
    pending = await check();
    updates.available = pending ? { version: pending.version, notes: pending.body ?? "" } : null;
    updates.checkedAt = Date.now();
  } catch (e) {
    updates.error = String(e);
  } finally {
    updates.checking = false;
  }
}

/** Downloads and runs the new installer, then starts the new version. */
export async function installUpdate(): Promise<void> {
  if (!pending || updates.installing) return;
  updates.installing = true;
  updates.progress = 0;
  updates.error = "";
  let total = 0;
  let done = 0;
  try {
    await pending.downloadAndInstall((event) => {
      if (event.event === "Started") total = event.data.contentLength ?? 0;
      else if (event.event === "Progress") {
        done += event.data.chunkLength;
        updates.progress = total ? Math.min(1, done / total) : 0;
      }
    });
    // On Windows the installer closes Gromit itself; elsewhere, start the new version.
    await relaunch();
  } catch (e) {
    updates.error = String(e);
    updates.installing = false;
  }
}
