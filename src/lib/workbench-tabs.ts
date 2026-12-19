import type { ScreenId } from "./nav";
import type { WorkbenchTab } from "./workbench-store";

/**
 * Moves a tab left (-1) or right (+1) strictly within its pinned/unpinned
 * partition while refusing to move the permanent Home tab.
 */
export function moveTabWithinPartition(
  tabs: readonly WorkbenchTab[],
  homeId: string,
  id: string,
  delta: -1 | 1,
): { tabs: WorkbenchTab[]; moved: boolean } {
  if (id === homeId) return { tabs: [...tabs], moved: false };
  const idx = tabs.findIndex((tab) => tab.id === id);
  const targetIdx = idx + delta;
  if (idx < 0 || targetIdx < 0 || targetIdx >= tabs.length) return { tabs: [...tabs], moved: false };
  const current = tabs[idx]!;
  const neighbor = tabs[targetIdx]!;
  if (neighbor.id === homeId || Boolean(current.pinned) !== Boolean(neighbor.pinned)) {
    return { tabs: [...tabs], moved: false };
  }
  const next = [...tabs];
  next[idx] = neighbor;
  next[targetIdx] = current;
  return { tabs: next, moved: true };
}

export const WORKBENCH_PREFS_KEY = "omnioffice.workbench.prefs.v1";

export interface WorkbenchPrefs {
  splitRatio?: number;
  railExpanded?: boolean;
  lastSplitScreen?: ScreenId;
}

export function clampRatio(ratio: number): number {
  return Math.min(0.72, Math.max(0.28, Number(ratio.toFixed(3))));
}

export function readPrefs(): WorkbenchPrefs {
  if (typeof window === "undefined" || typeof window.localStorage === "undefined") return {};
  try {
    const raw = window.localStorage.getItem(WORKBENCH_PREFS_KEY);
    if (!raw) return {};
    const parsed = JSON.parse(raw) as WorkbenchPrefs;
    return {
      splitRatio: typeof parsed.splitRatio === "number" ? clampRatio(parsed.splitRatio) : undefined,
      railExpanded: typeof parsed.railExpanded === "boolean" ? parsed.railExpanded : undefined,
      lastSplitScreen: typeof parsed.lastSplitScreen === "string" ? parsed.lastSplitScreen : undefined,
    };
  } catch {
    return {};
  }
}

export function writePrefs(patch: WorkbenchPrefs): void {
  if (typeof window === "undefined" || typeof window.localStorage === "undefined") return;
  try {
    window.localStorage.setItem(WORKBENCH_PREFS_KEY, JSON.stringify({ ...readPrefs(), ...patch }));
  } catch {
    // Ignore storage quota or private-mode failures.
  }
}

export function clearWorkbenchPrefs(): void {
  if (typeof window === "undefined" || typeof window.localStorage === "undefined") return;
  try {
    window.localStorage.removeItem(WORKBENCH_PREFS_KEY);
  } catch {
    /* ignore */
  }
}
