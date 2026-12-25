import { create } from "zustand";
import type { ScreenId } from "./nav";
import { fileBaseName } from "./format";
import {
  WORKBENCH_PREFS_KEY,
  clampRatio,
  clearWorkbenchPrefs,
  moveTabWithinPartition,
  readPrefs,
  writePrefs,
} from "./workbench-tabs";
export { WORKBENCH_PREFS_KEY, clearWorkbenchPrefs };

export type UiDensity = "comfortable" | "compact";

export interface WorkbenchTab {
  id: string;
  screen: ScreenId;
  files: string[];
  title?: string;
  pinned?: boolean;
}

export const HOME_TAB_ID = "tab-home";
export const MAX_WORKBENCH_TABS = 12;

let nextTabSeq = 1;

function makeTabId(screen: ScreenId): string {
  return `tab-${screen}-${nextTabSeq++}`;
}

function tabTitleFromFiles(files: string[]): string | undefined {
  if (files.length === 0) return undefined;
  const first = fileBaseName(files[0]);
  return files.length === 1 ? first : `${first} (+${files.length - 1})`;
}

/** Publishes the chosen UI density on the document root for CSS rules. */
export function applyDensity(density: UiDensity | undefined): void {
  if (typeof document === "undefined") return;
  document.documentElement.dataset.density = density === "compact" ? "compact" : "comfortable";
}

interface WorkbenchState {
  tabs: WorkbenchTab[];
  activeTabId: string;
  splitScreen: ScreenId | null;
  splitFiles: string[];
  splitRatio: number;
  lastSplitScreen: ScreenId;
  railExpanded: boolean;
  syncScreen: (screen: ScreenId, files: string[]) => void;
  activateTab: (id: string) => WorkbenchTab | null;
  closeTab: (id: string) => WorkbenchTab | null;
  closeOtherTabs: (id: string) => WorkbenchTab | null;
  closeTabsToRight: (id: string) => WorkbenchTab | null;
  togglePinTab: (id: string) => void;
  reorderTab: (fromId: string, toId: string) => void;
  moveTabBy: (id: string, delta: -1 | 1) => boolean;
  cycleTab: (delta: 1 | -1) => WorkbenchTab | null;
  openSplit: (screen: ScreenId, files?: string[]) => void;
  closeSplit: () => void;
  toggleSplit: (defaultScreen?: ScreenId, files?: string[]) => void;
  swapSplitPanes: (mainScreen: ScreenId, mainFiles: string[]) => { screen: ScreenId; files: string[] } | null;
  setSplitRatio: (ratio: number) => void;
  resetSplitRatio: () => void;
  toggleRailExpanded: () => void;
  setRailExpanded: (expanded: boolean) => void;
  applyWorkspaceSnapshot: (snapshot: {
    tabs: Array<Omit<WorkbenchTab, "id">>;
    activeIndex: number;
    splitScreen: ScreenId | null;
    splitFiles: string[];
    splitRatio?: number;
  }) => WorkbenchTab;
  reset: () => void;
}

const INITIAL_TABS: WorkbenchTab[] = [{ id: HOME_TAB_ID, screen: "home", files: [], pinned: true }];
const initialPrefs = readPrefs();

export const useWorkbench = create<WorkbenchState>((set, get) => ({
  tabs: INITIAL_TABS,
  activeTabId: HOME_TAB_ID,
  splitScreen: null,
  splitFiles: [],
  splitRatio: initialPrefs.splitRatio ?? 0.52,
  lastSplitScreen: initialPrefs.lastSplitScreen ?? "ai",
  railExpanded: initialPrefs.railExpanded ?? false,

  syncScreen: (screen, files) => {
    const { tabs } = get();
    if (screen === "home") {
      const nextTabs = tabs.map((tab) => (tab.id === HOME_TAB_ID ? { ...tab, files: [...files] } : tab));
      set({ tabs: nextTabs, activeTabId: HOME_TAB_ID });
      return;
    }

    const firstFile = files[0] ?? "";
    const existing = tabs.find((tab) => {
      if (tab.screen !== screen) return false;
      if (screen === "reader" && firstFile) return (tab.files[0] ?? "") === firstFile;
      return true;
    });

    if (existing) {
      const title = tabTitleFromFiles(files) ?? existing.title;
      const nextTabs = tabs.map((tab) => (tab.id === existing.id ? { ...tab, files: [...files], title } : tab));
      set({ tabs: nextTabs, activeTabId: existing.id });
      return;
    }

    const created: WorkbenchTab = {
      id: makeTabId(screen),
      screen,
      files: [...files],
      title: tabTitleFromFiles(files),
    };
    const nextTabs = [...tabs, created];
    while (nextTabs.length > MAX_WORKBENCH_TABS) {
      const evictIndex = nextTabs.findIndex((tab) => !tab.pinned && tab.id !== created.id);
      if (evictIndex < 0) break;
      nextTabs.splice(evictIndex, 1);
    }
    set({ tabs: nextTabs, activeTabId: created.id });
  },

  activateTab: (id) => {
    const target = get().tabs.find((tab) => tab.id === id) ?? null;
    if (!target) return null;
    set({ activeTabId: target.id });
    return target;
  },

  closeTab: (id) => {
    const { tabs, activeTabId } = get();
    const index = tabs.findIndex((tab) => tab.id === id);
    if (index < 0 || tabs[index].pinned) return null;
    const nextTabs = tabs.filter((tab) => tab.id !== id);
    if (nextTabs.length === 0) {
      set({ tabs: INITIAL_TABS, activeTabId: HOME_TAB_ID });
      return INITIAL_TABS[0];
    }
    if (activeTabId !== id) {
      set({ tabs: nextTabs });
      return null;
    }
    const fallback = nextTabs[Math.max(0, index - 1)] ?? nextTabs[0];
    set({ tabs: nextTabs, activeTabId: fallback.id });
    return fallback;
  },

  closeOtherTabs: (id: string) => {
    const { tabs } = get();
    const target = tabs.find((tab) => tab.id === id) ?? tabs[0];
    if (!target) return null;
    const nextTabs = tabs.filter((tab) => tab.pinned || tab.id === target.id);
    set({ tabs: nextTabs, activeTabId: target.id });
    return target;
  },

  closeTabsToRight: (id) => {
    const { tabs, activeTabId } = get();
    const index = tabs.findIndex((tab) => tab.id === id);
    if (index < 0) return null;
    let activeRemoved = false;
    const nextTabs = tabs.filter((tab, tabIndex) => {
      const remove = tabIndex > index && !tab.pinned;
      if (remove && tab.id === activeTabId) activeRemoved = true;
      return !remove;
    });
    if (nextTabs.length === tabs.length) return null;
    const fallback = activeRemoved ? tabs[index] : null;
    set({ tabs: nextTabs, activeTabId: fallback ? fallback.id : activeTabId });
    return fallback;
  },

  togglePinTab: (id) => {
    if (id === HOME_TAB_ID) return;
    const { tabs } = get();
    const target = tabs.find((tab) => tab.id === id);
    if (!target) return;
    const nextTarget: WorkbenchTab = { ...target, pinned: !target.pinned };
    const home = tabs.filter((tab) => tab.id === HOME_TAB_ID);
    const rest = tabs.filter((tab) => tab.id !== HOME_TAB_ID && tab.id !== id);
    const pinned = rest.filter((tab) => tab.pinned);
    const unpinned = rest.filter((tab) => !tab.pinned);
    set({ tabs: [...home, ...pinned, nextTarget, ...unpinned] });
  },

  reorderTab: (fromId, toId) => {
    if (fromId === toId || fromId === HOME_TAB_ID || toId === HOME_TAB_ID) return;
    const { tabs } = get();
    const fromIndex = tabs.findIndex((tab) => tab.id === fromId);
    const toIndex = tabs.findIndex((tab) => tab.id === toId);
    if (fromIndex < 0 || toIndex < 0) return;
    if (Boolean(tabs[fromIndex].pinned) !== Boolean(tabs[toIndex].pinned)) return;
    const next = [...tabs];
    const [moved] = next.splice(fromIndex, 1);
    next.splice(toIndex, 0, moved);
    set({ tabs: next });
  },
  moveTabBy: (id, delta) => {
    const res = moveTabWithinPartition(get().tabs, HOME_TAB_ID, id, delta);
    if (res.moved) set({ tabs: res.tabs });
    return res.moved;
  },

  cycleTab: (delta) => {
    const { tabs, activeTabId } = get();
    if (tabs.length <= 1) return tabs[0] ?? null;
    const currentIndex = Math.max(
      0,
      tabs.findIndex((tab) => tab.id === activeTabId),
    );
    const nextIndex = (currentIndex + delta + tabs.length) % tabs.length;
    const target = tabs[nextIndex] ?? null;
    if (target) set({ activeTabId: target.id });
    return target;
  },

  openSplit: (screen, files = []) => {
    writePrefs({ lastSplitScreen: screen });
    set({ splitScreen: screen, splitFiles: [...files], lastSplitScreen: screen });
  },

  closeSplit: () => set({ splitScreen: null, splitFiles: [] }),

  toggleSplit: (defaultScreen, files = []) => {
    const { splitScreen, lastSplitScreen } = get();
    if (splitScreen) {
      set({ splitScreen: null, splitFiles: [] });
    } else {
      const target = defaultScreen ?? lastSplitScreen ?? "ai";
      writePrefs({ lastSplitScreen: target });
      set({ splitScreen: target, splitFiles: [...files], lastSplitScreen: target });
    }
  },

  swapSplitPanes: (mainScreen, mainFiles) => {
    const { splitScreen, splitFiles } = get();
    if (!splitScreen) return null;
    const previous = { screen: splitScreen, files: [...splitFiles] };
    writePrefs({ lastSplitScreen: mainScreen });
    set({ splitScreen: mainScreen, splitFiles: [...mainFiles], lastSplitScreen: mainScreen });
    return previous;
  },

  setSplitRatio: (ratio) => {
    const clamped = clampRatio(ratio);
    writePrefs({ splitRatio: clamped });
    set({ splitRatio: clamped });
  },

  resetSplitRatio: () => get().setSplitRatio(0.5),

  toggleRailExpanded: () =>
    set((s) => {
      const next = !s.railExpanded;
      writePrefs({ railExpanded: next });
      return { railExpanded: next };
    }),
  setRailExpanded: (railExpanded) => {
    writePrefs({ railExpanded });
    set({ railExpanded });
  },

  applyWorkspaceSnapshot: (snapshot) => {
    const rest = snapshot.tabs.slice(0, MAX_WORKBENCH_TABS - 1).map((tab) => ({
      id: makeTabId(tab.screen),
      screen: tab.screen,
      files: [...tab.files],
      title: tab.title ?? tabTitleFromFiles(tab.files),
      pinned: tab.pinned,
    }));
    const tabs: WorkbenchTab[] = [INITIAL_TABS[0]!, ...rest];
    const active = rest[snapshot.activeIndex] ?? rest[0] ?? INITIAL_TABS[0]!;
    const splitRatio = snapshot.splitRatio !== undefined ? clampRatio(snapshot.splitRatio) : get().splitRatio;
    writePrefs({ splitRatio });
    set({
      tabs,
      activeTabId: active.id,
      splitScreen: snapshot.splitScreen,
      splitFiles: [...snapshot.splitFiles],
      splitRatio,
    });
    return active;
  },

  reset: () => {
    clearWorkbenchPrefs();
    set({
      tabs: INITIAL_TABS,
      activeTabId: HOME_TAB_ID,
      splitScreen: null,
      splitFiles: [],
      splitRatio: 0.52,
      lastSplitScreen: "ai",
      railExpanded: false,
    });
  },
}));
