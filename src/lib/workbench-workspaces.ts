/** Named Workbench Workspaces persistence (tabs + split pane presets). */
import type { ScreenId } from "./nav";
import type { WorkbenchTab } from "./workbench-store";

export const WORKSPACES_STORAGE_KEY = "omnioffice.workbench.workspaces.v1";

export interface WorkspaceTabSnapshot {
  screen: ScreenId;
  files: string[];
  title?: string;
  pinned?: boolean;
}

export interface SavedWorkspace {
  id: string;
  name: string;
  tabs: WorkspaceTabSnapshot[];
  activeIndex: number;
  splitScreen: ScreenId | null;
  splitFiles: string[];
  splitRatio: number;
  updatedAt: string;
  builtin?: boolean;
}

export const BUILTIN_WORKSPACES: SavedWorkspace[] = [
  {
    id: "builtin-review",
    name: "workbench.workspacePreset.review",
    tabs: [{ screen: "reader", files: [] }],
    activeIndex: 0,
    splitScreen: "ai",
    splitFiles: [],
    splitRatio: 0.56,
    updatedAt: "",
    builtin: true,
  },
  {
    id: "builtin-office",
    name: "workbench.workspacePreset.office",
    tabs: [{ screen: "office", files: [] }],
    activeIndex: 0,
    splitScreen: "vault",
    splitFiles: [],
    splitRatio: 0.6,
    updatedAt: "",
    builtin: true,
  },
  {
    id: "builtin-pdf",
    name: "workbench.workspacePreset.pdf",
    tabs: [{ screen: "pdfStudio", files: [] }],
    activeIndex: 0,
    splitScreen: "tools",
    splitFiles: [],
    splitRatio: 0.58,
    updatedAt: "",
    builtin: true,
  },
];

function validWorkspace(raw: unknown): SavedWorkspace | null {
  if (!raw || typeof raw !== "object") return null;
  const obj = raw as Partial<SavedWorkspace>;
  if (typeof obj.id !== "string" || typeof obj.name !== "string" || !obj.name.trim()) return null;
  if (!Array.isArray(obj.tabs)) return null;
  const tabs: WorkspaceTabSnapshot[] = obj.tabs
    .filter((t): t is WorkspaceTabSnapshot => Boolean(t && typeof t === "object" && typeof t.screen === "string"))
    .map((t) => ({
      screen: t.screen,
      files: Array.isArray(t.files) ? t.files.filter((f): f is string => typeof f === "string") : [],
      title: typeof t.title === "string" ? t.title : undefined,
      pinned: typeof t.pinned === "boolean" ? t.pinned : undefined,
    }));
  const ratio = typeof obj.splitRatio === "number" && Number.isFinite(obj.splitRatio) ? obj.splitRatio : 0.52;
  return {
    id: obj.id,
    name: obj.name.trim(),
    tabs,
    activeIndex: typeof obj.activeIndex === "number" ? Math.max(0, Math.floor(obj.activeIndex)) : 0,
    splitScreen: typeof obj.splitScreen === "string" ? obj.splitScreen : null,
    splitFiles: Array.isArray(obj.splitFiles) ? obj.splitFiles.filter((f): f is string => typeof f === "string") : [],
    splitRatio: Math.min(0.72, Math.max(0.28, ratio)),
    updatedAt: typeof obj.updatedAt === "string" ? obj.updatedAt : "",
  };
}

export function loadSavedWorkspaces(): SavedWorkspace[] {
  if (typeof window === "undefined" || typeof window.localStorage === "undefined") return [];
  try {
    const raw = window.localStorage.getItem(WORKSPACES_STORAGE_KEY);
    if (!raw) return [];
    const parsed: unknown = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    return parsed.map(validWorkspace).filter((w): w is SavedWorkspace => w !== null);
  } catch {
    return [];
  }
}

function persist(list: SavedWorkspace[]): void {
  if (typeof window === "undefined" || typeof window.localStorage === "undefined") return;
  try {
    window.localStorage.setItem(WORKSPACES_STORAGE_KEY, JSON.stringify(list));
  } catch {
    // Ignore storage quota failures.
  }
}

export function snapshotFromState(
  name: string,
  tabs: WorkbenchTab[],
  activeTabId: string,
  splitScreen: ScreenId | null,
  splitFiles: string[],
  splitRatio: number,
): SavedWorkspace {
  const nonHome = tabs.filter((t) => t.screen !== "home");
  const activeIdx = Math.max(
    0,
    nonHome.findIndex((t) => t.id === activeTabId),
  );
  return {
    id: `ws-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 6)}`,
    name: name.trim(),
    tabs: nonHome.map((t) => ({ screen: t.screen, files: [...t.files], title: t.title, pinned: t.pinned })),
    activeIndex: activeIdx,
    splitScreen,
    splitFiles: [...splitFiles],
    splitRatio,
    updatedAt: new Date().toISOString(),
  };
}

export function saveWorkspace(workspace: SavedWorkspace): SavedWorkspace[] {
  const existing = loadSavedWorkspaces().filter((w) => w.id !== workspace.id && w.name !== workspace.name);
  const next = [workspace, ...existing].slice(0, 20);
  persist(next);
  return next;
}

export function deleteWorkspace(id: string): SavedWorkspace[] {
  const next = loadSavedWorkspaces().filter((w) => w.id !== id);
  persist(next);
  return next;
}

export function exportWorkspacesJson(list: SavedWorkspace[] = loadSavedWorkspaces()): string {
  return JSON.stringify(list, null, 2);
}

export function importWorkspacesJson(raw: string): SavedWorkspace[] {
  const parsed: unknown = JSON.parse(raw);
  if (!Array.isArray(parsed)) throw new Error("Expected a JSON array of workspaces.");
  const imported = parsed.map(validWorkspace).filter((w): w is SavedWorkspace => w !== null);
  const merged = [...imported];
  for (const prev of loadSavedWorkspaces()) {
    if (!merged.some((item) => item.id === prev.id || item.name === prev.name)) merged.push(prev);
  }
  const capped = merged.slice(0, 20);
  persist(capped);
  return capped;
}
