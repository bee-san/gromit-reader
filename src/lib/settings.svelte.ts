import { api } from "./api";

/** Every setting, with its default. Values are stored as JSON in library.sqlite. */
const DEFAULTS = {
  "reader.fontSize": 22,
  "reader.furigana": true,
  /** Link Gromit's Hachidori to the one in your browser, through Hachidori Relay. */
  "hachidori.link": true,
};

export type Settings = typeof DEFAULTS;
export type SettingKey = keyof Settings;

export const settings: Settings = $state({ ...DEFAULTS });

let loading: Promise<void> | null = null;

/** Loads the saved settings once; later calls wait on the same load. */
export function loadSettings(): Promise<void> {
  loading ??= api
    .getSettings()
    .then((saved) => {
      for (const key of Object.keys(DEFAULTS) as SettingKey[]) {
        const value = saved[key];
        // A value of the wrong type (from an older version, say) keeps the default.
        if (typeof value === typeof DEFAULTS[key]) (settings as Record<SettingKey, unknown>)[key] = value;
      }
    })
    .catch((e) => console.error("settings:", e));
  return loading;
}

export function setSetting<K extends SettingKey>(key: K, value: Settings[K]): Promise<void> {
  settings[key] = value;
  return api.setSetting(key, value).catch((e) => console.error(`saving ${key}:`, e));
}
