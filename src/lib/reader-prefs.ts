import type { ReaderLayoutMode, ReaderScrollMode, ReaderTheme } from "./reader-search";

export const READER_PREFS_KEY = "omnioffice.reader.prefs.v1";

export interface ReaderPrefs {
  theme?: ReaderTheme;
  layoutMode?: ReaderLayoutMode;
  scrollMode?: ReaderScrollMode;
  coverAlone?: boolean;
}

const VALID_THEMES = new Set<ReaderTheme>(["paper", "sepia", "night"]);
const VALID_LAYOUTS = new Set<ReaderLayoutMode>(["single", "spread"]);
const VALID_SCROLL_MODES = new Set<ReaderScrollMode>(["continuous", "paged"]);

/** Reads global (path-free) PDF Reader view preferences from localStorage. */
export function readReaderPrefs(): ReaderPrefs {
  if (typeof window === "undefined" || typeof window.localStorage === "undefined") return {};
  try {
    const raw = window.localStorage.getItem(READER_PREFS_KEY);
    if (!raw) return {};
    const parsed = JSON.parse(raw) as Record<string, unknown>;
    const prefs: ReaderPrefs = {};
    if (typeof parsed.theme === "string" && VALID_THEMES.has(parsed.theme as ReaderTheme)) {
      prefs.theme = parsed.theme as ReaderTheme;
    }
    if (typeof parsed.layoutMode === "string" && VALID_LAYOUTS.has(parsed.layoutMode as ReaderLayoutMode)) {
      prefs.layoutMode = parsed.layoutMode as ReaderLayoutMode;
    }
    if (typeof parsed.scrollMode === "string" && VALID_SCROLL_MODES.has(parsed.scrollMode as ReaderScrollMode)) {
      prefs.scrollMode = parsed.scrollMode as ReaderScrollMode;
    }
    if (typeof parsed.coverAlone === "boolean") {
      prefs.coverAlone = parsed.coverAlone;
    }
    return prefs;
  } catch {
    return {};
  }
}

/** Merges and saves path-free PDF Reader view preferences. */
export function writeReaderPrefs(patch: ReaderPrefs): void {
  if (typeof window === "undefined" || typeof window.localStorage === "undefined") return;
  try {
    const next: ReaderPrefs = { ...readReaderPrefs(), ...patch };
    window.localStorage.setItem(READER_PREFS_KEY, JSON.stringify(next));
  } catch {
    // Ignore storage quota or private-mode errors.
  }
}

/** Removes stored Reader preferences (wired into Settings storage cleanup). */
export function clearReaderPrefs(): void {
  if (typeof window === "undefined" || typeof window.localStorage === "undefined") return;
  try {
    window.localStorage.removeItem(READER_PREFS_KEY);
  } catch {
    // Ignore storage errors.
  }
}
