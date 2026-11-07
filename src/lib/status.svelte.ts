import { listen } from "@tauri-apps/api/event";
import { api, type DevicePosition, type HachidoriInfo, type HostStatus } from "./api";
import { reloadSettings, settings } from "./settings.svelte";

/**
 * Live state shared by the title bar, the nav rail and Settings: Hachidori,
 * AnkiConnect and Matcha sync.
 */
export const status = $state({
  hachidori: null as HachidoriInfo | null,
  anki: null as { available: boolean; version: number; detail: string } | null,
  sync: {
    state: "idle" as "idle" | "syncing" | "done" | "error",
    error: "",
  },
  /** Other devices' last known places, newest first. */
  devices: [] as DevicePosition[],
});

let listening = false;

export async function refreshHachidori() {
  try {
    status.hachidori = await api.hachidoriInfo();
  } catch {
    status.hachidori = null;
  }
  if (!listening) {
    listening = true;
    listen<HostStatus>("hachidori-status", (event) => {
      if (status.hachidori) status.hachidori.status = event.payload;
    }).catch(() => {});
  }
}

export async function refreshAnki() {
  status.anki = await api.ankiStatus().catch((e) => ({ available: false, version: 0, detail: String(e) }));
}

export async function refreshDevices() {
  status.devices = await api.devicePositions().catch(() => []);
}

export const syncConfigured = () => !!settings["sync.key"] && !!settings["sync.user"];

/** "Sync now", shared by the Library, Insights and Settings. */
export async function syncNow() {
  if (status.sync.state === "syncing") return;
  status.sync.state = "syncing";
  status.sync.error = "";
  try {
    const result = await api.syncNow();
    status.sync.state = result.error ? "error" : "done";
    status.sync.error = result.error ?? "";
    await reloadSettings();
    await refreshDevices();
  } catch (e) {
    status.sync.state = "error";
    status.sync.error = String(e);
  }
}

/** Each device's newest sync, for the device lists. */
export function deviceSummaries(devices: DevicePosition[]): { device: string; at: number; books: number }[] {
  const byDevice = new Map<string, { device: string; at: number; books: number }>();
  for (const d of devices) {
    const entry = byDevice.get(d.device) ?? { device: d.device, at: 0, books: 0 };
    entry.at = Math.max(entry.at, d.updatedAt);
    entry.books += 1;
    byDevice.set(d.device, entry);
  }
  return [...byDevice.values()].sort((a, b) => b.at - a.at);
}

/** The Hachidori chip's tone and words. */
export function hachidoriTone(info: HachidoriInfo | null): "good" | "wait" | "bad" {
  if (!info?.supported || !info.prepared) return info?.supported ? "bad" : "wait";
  switch (info.status?.state) {
    case "linked":
    case "standalone":
      return "good";
    case "error":
      return "bad";
    default:
      return "wait";
  }
}
