import { create } from "zustand";
import {
  addRecent as apiAddRecent,
  clearRecent as apiClearRecent,
  updateRecentPage as apiUpdateRecentPage,
  loadRecent,
  loadSettings,
  ocrLanguages,
  saveSettings,
  engineStatus,
  toAppError,
} from "./api";
import {
  DEFAULT_SETTINGS,
  type AppError,
  type EngineStatus,
  type OcrLanguage,
  type RecentAdd,
  type RecentEntry,
  type Settings,
} from "./types";
import { paintAccent } from "./accent";
import { setKeybindingOverrides } from "./commands";
import { applyDensity } from "./workbench-store";
import { rememberRecentNames as withNames } from "./file-token-names";

interface SettingsState {
  settings: Settings;
  loaded: boolean;
  engine: EngineStatus | null;
  languages: OcrLanguage[];
  init: () => Promise<void>;
  update: (patch: Partial<Settings>) => Promise<void>;
}

export const useSettings = create<SettingsState>((set, get) => ({
  settings: DEFAULT_SETTINGS,
  loaded: false,
  engine: null,
  languages: [],
  init: async () => {
    try {
      const [stored, engine, languages] = await Promise.all([
        loadSettings().catch(() => ({})),
        engineStatus().catch(() => null),
        ocrLanguages().catch(() => []),
      ]);
      // An existing settings file means this is not a first run.
      const upgraded = Object.keys(stored).length > 0;
      const settings: Settings = { ...DEFAULT_SETTINGS, onboardingDone: upgraded, ...stored };
      if (!upgraded) {
        // First run: follow the OS language (Turkish Windows, Turkish UI/OCR).
        const osLanguage = typeof navigator !== "undefined" ? navigator.language : "";
        if (/^tr\b/i.test(osLanguage)) {
          settings.language = "tr";
          settings.ocrLanguages = ["tur", "eng"];
        }
      }
      set({ settings, engine, languages, loaded: true });
      applyTheme(settings.theme);
      applyDensity(settings.uiDensity);
      setKeybindingOverrides(settings.shortcutOverrides);
      void import("./api").then(({ logFrontend }) => logFrontend("info", `engines: ${JSON.stringify(engine)}`));
    } catch {
      set({ loaded: true });
    }
  },
  update: async (patch) => {
    const next = { ...get().settings, ...patch };
    set({ settings: next });
    if (patch.theme || patch.accent) applyTheme(next.theme);
    if (patch.uiDensity) applyDensity(next.uiDensity);
    if (patch.shortcutOverrides !== undefined) setKeybindingOverrides(next.shortcutOverrides);
    await saveSettings(next).catch(() => undefined);
  },
}));

/** Detaches the OS colour-scheme listener of the "system" theme, if any. */
let stopSystemThemeWatch: (() => void) | null = null;
/** Whether the applied theme is dark, as state so React follows OS changes too. */
const useAppliedDark = create<{ dark: boolean }>(() => ({ dark: true }));
/** True while the applied theme is dark (the "system" theme resolves live). */
export const useIsDarkTheme = () => useAppliedDark((state) => state.dark);

function paintTheme(theme: Settings["theme"]) {
  const root = document.documentElement;
  const prefersDark =
    theme === "system"
      ? window.matchMedia("(prefers-color-scheme: dark)").matches
      : theme === "dark" || theme === "midnight";
  useAppliedDark.setState({ dark: prefersDark });
  root.classList.toggle("dark", prefersDark);
  root.dataset.theme = theme === "system" ? (prefersDark ? "dark" : "light") : theme;
  paintAccent(root, useSettings.getState().settings.accent, theme);
}

/**
 * Applies the theme. While it is "system" the OS colour scheme is followed
 * live (the listener is replaced on every call, so repeated calls never stack
 * and an explicit theme detaches it).
 */
export function applyTheme(theme: Settings["theme"]) {
  stopSystemThemeWatch?.();
  stopSystemThemeWatch = null;
  paintTheme(theme);
  if (theme !== "system") return;
  const query = window.matchMedia("(prefers-color-scheme: dark)");
  const onChange = () => paintTheme("system");
  if (typeof query.addEventListener === "function") {
    query.addEventListener("change", onChange);
    stopSystemThemeWatch = () => query.removeEventListener("change", onChange);
  } else {
    // Safari < 14 and old Android WebViews only know the legacy API.
    query.addListener(onChange);
    stopSystemThemeWatch = () => query.removeListener(onChange);
  }
}
// ---------------------------------------------------------------------------
// Toasts
// ---------------------------------------------------------------------------
export interface Toast {
  id: number;
  kind: "info" | "success" | "error";
  title: string;
  detail?: string;
}

interface ToastState {
  toasts: Toast[];
  push: (toast: Omit<Toast, "id">) => void;
  dismiss: (id: number) => void;
}

let toastCounter = 1;

export const useToasts = create<ToastState>((set, get) => ({
  toasts: [],
  push: (toast) => {
    const id = toastCounter++;
    set({ toasts: [...get().toasts, { ...toast, id }] });
    setTimeout(() => get().dismiss(id), toast.kind === "error" ? 9000 : 4200);
  },
  dismiss: (id) => set({ toasts: get().toasts.filter((t) => t.id !== id) }),
}));

// ---------------------------------------------------------------------------
// Jobs / progress (re-exported from the single unified jobs store)
// ---------------------------------------------------------------------------

export { useJobProgress, useJobs } from "./jobs";

// ---------------------------------------------------------------------------
// Recent files (paths + timestamps only)
// ---------------------------------------------------------------------------

interface RecentState {
  entries: RecentEntry[];
  refresh: () => Promise<void>;
  add: (entry: RecentAdd) => Promise<void>;
  setLastPage: (tokenOrPath: string, page: number) => Promise<void>;
  clear: () => Promise<void>;
}

export const useRecent = create<RecentState>((set) => ({
  entries: [],
  refresh: async () => set({ entries: withNames((await loadRecent().catch(() => [])) ?? []) }),
  add: async (entry) => {
    await apiAddRecent(entry).catch(() => undefined);
    set({ entries: withNames((await loadRecent().catch(() => [])) ?? []) });
  },
  setLastPage: async (tokenOrPath, page) => {
    if (page < 1) return;
    set((s) => ({ entries: (s.entries ?? []).map((e) => (e.token === tokenOrPath ? { ...e, lastPage: page } : e)) }));
    await apiUpdateRecentPage(tokenOrPath, page).catch(() => undefined);
  },
  clear: async () => {
    await apiClearRecent().catch(() => undefined);
    set({ entries: [] });
  },
}));

// ---------------------------------------------------------------------------
// Drop routing: the active screen registers a handler for OS file drops.
// ---------------------------------------------------------------------------

interface DropState {
  handler: ((paths: string[]) => void) | null;
  setHandler: (handler: ((paths: string[]) => void) | null) => void;
}

export const useDrop = create<DropState>((set) => ({
  handler: null,
  setHandler: (handler) => set({ handler }),
}));

// ---------------------------------------------------------------------------
// Development launch context (screenshot/validation automation only)
// ---------------------------------------------------------------------------

interface DevState {
  startScreen: string | null;
  newTab: string | null;
  files: string[] | null;
  autoRun: boolean;
  tab: string | null;
  set: (context: {
    startScreen: string | null;
    newTab?: string | null;
    files: string[] | null;
    autoRun: boolean;
    tab?: string | null;
  }) => void;
}

export const useDev = create<DevState>((set) => ({
  startScreen: null,
  newTab: null,
  files: null,
  autoRun: false,
  tab: null,
  set: (context) => set({ ...context, newTab: context.newTab ?? null, tab: context.tab ?? null }),
}));

// ---------------------------------------------------------------------------
// Password prompting (shared modal)
// ---------------------------------------------------------------------------

interface PasswordState {
  request: {
    path: string;
    name: string;
    resolve: (password: string | null) => void;
  } | null;
  ask: (path: string, name: string) => Promise<string | null>;
  answer: (password: string | null) => void;
}

export const usePasswordPrompt = create<PasswordState>((set, get) => ({
  request: null,
  ask: (path, name) =>
    new Promise<string | null>((resolve) => {
      set({ request: { path, name, resolve } });
    }),
  answer: (password) => {
    const current = get().request;
    if (current) {
      current.resolve(password);
      set({ request: null });
    }
  },
}));

// ---------------------------------------------------------------------------
// Overwrite confirmation (global dialog, used by every tool session)
// ---------------------------------------------------------------------------

interface OverwriteState {
  prompt: { fileName: string; resolve: (mode: "error" | "replace" | "unique_name" | null) => void } | null;
  ask: (fileName: string) => Promise<"error" | "replace" | "unique_name" | null>;
  answer: (mode: "error" | "replace" | "unique_name" | null) => void;
}

export const useOverwritePrompt = create<OverwriteState>((set, get) => ({
  prompt: null,
  ask: (fileName) =>
    new Promise((resolve) => {
      set({ prompt: { fileName, resolve } });
    }),
  answer: (mode) => {
    const current = get().prompt;
    if (current) {
      current.resolve(mode);
      set({ prompt: null });
    }
  },
}));

/** User-facing text for any thrown value: localized message when available, else technical detail. */
export function errorMessage(
  error: unknown,
  t: (key: string, params?: Record<string, string | number>) => string,
): string {
  const appError: AppError = toAppError(error);
  const key = `errors.${appError.code}`;
  const localized = t(key);
  return localized === key ? appError.message : localized;
}

/** Reports an error to the user with a localized, friendly message. */
export function reportError(error: unknown, t: (key: string, params?: Record<string, string | number>) => string) {
  const appError: AppError = toAppError(error);
  // Diagnostics: error code + message only (never document content).
  void import("./api").then(({ logFrontend }) => logFrontend("app-error", `${appError.code}: ${appError.message}`));
  useToasts.getState().push({
    kind: "error",
    title: t("errors.title"),
    detail: errorMessage(error, t),
  });
}
