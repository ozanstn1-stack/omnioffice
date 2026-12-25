import { registerCommand, unregisterCommand } from "./commands";
import type { Navigate, ScreenId } from "./nav";
import { usePrivacyLock } from "./privacy-lock";
import { enabledRoutes } from "./routes";
import { HOME_TAB_ID, useWorkbench } from "./workbench-store";

interface GlobalCommandDeps {
  compactNav: boolean;
  screen: ScreenId;
  navigate: Navigate;
  pickFiles: () => void;
  openPalette: () => void;
  openSearch: () => void;
  onSwapSplit?: () => void;
}

/** Registers view navigation, global search/palette, and desktop workbench commands. */
export function registerAppCommands({
  compactNav,
  screen,
  navigate,
  pickFiles,
  openPalette,
  openSearch,
  onSwapSplit,
}: GlobalCommandDeps): () => void {
  for (const view of enabledRoutes()) {
    registerCommand({
      id: `view.${view.id}`,
      titleKey: view.labelKey,
      category: view.category,
      keybinding: view.keybinding,
      enabled: () => true,
      execute: () => navigate(view.id),
    });
  }
  registerCommand({
    id: "file.open",
    titleKey: "common.openFile",
    category: "file",
    keybinding: "Ctrl+O",
    enabled: () => true,
    execute: () => pickFiles(),
  });
  registerCommand({
    id: "app.commandPalette",
    titleKey: "palette.open",
    category: "view",
    keybinding: "Ctrl+Shift+P",
    enabled: () => true,
    execute: openPalette,
  });
  registerCommand({
    id: "app.globalSearch",
    titleKey: "palette.search",
    category: "view",
    keybinding: "Ctrl+Shift+F",
    enabled: () => true,
    execute: openSearch,
  });
  registerCommand({
    id: "app.quickOmnibar",
    titleKey: "workbench.commandHint",
    category: "view",
    keybinding: "Ctrl+K",
    enabled: () => true,
    execute: openSearch,
  });
  registerCommand({
    id: "app.lockNow",
    titleKey: "privacyLock.lockNow",
    category: "settings",
    keybinding: "Ctrl+Alt+L",
    enabled: () => usePrivacyLock.getState().status.enabled,
    execute: () => usePrivacyLock.getState().lockNow(),
  });
  registerCommand({
    id: "workbench.toggleSplit",
    titleKey: "workbench.toggleSplitCmd",
    category: "view",
    keybinding: "Ctrl+\\",
    enabled: () => !compactNav,
    execute: () => {
      const wb = useWorkbench.getState();
      const active = wb.tabs.find((tab) => tab.id === wb.activeTabId);
      wb.toggleSplit(screen === "ai" ? "reader" : undefined, active?.files ?? []);
    },
  });
  registerCommand({
    id: "workbench.nextTab",
    titleKey: "workbench.nextTabCmd",
    category: "view",
    keybinding: "Ctrl+Shift+]",
    enabled: () => !compactNav,
    execute: () => {
      const next = useWorkbench.getState().cycleTab(1);
      if (next) navigate(next.screen, { files: next.files });
    },
  });
  registerCommand({
    id: "workbench.prevTab",
    titleKey: "workbench.prevTabCmd",
    category: "view",
    keybinding: "Ctrl+Shift+[",
    enabled: () => !compactNav,
    execute: () => {
      const prev = useWorkbench.getState().cycleTab(-1);
      if (prev) navigate(prev.screen, { files: prev.files });
    },
  });
  registerCommand({
    id: "workbench.swapSplit",
    titleKey: "workbench.swapSplitCmd",
    category: "view",
    enabled: () => !compactNav && Boolean(onSwapSplit) && useWorkbench.getState().splitScreen !== null,
    execute: () => onSwapSplit?.(),
  });
  registerCommand({
    id: "workbench.togglePinTab",
    titleKey: "workbench.togglePinTabCmd",
    category: "view",
    enabled: () => !compactNav && useWorkbench.getState().activeTabId !== HOME_TAB_ID,
    execute: () => {
      const wb = useWorkbench.getState();
      wb.togglePinTab(wb.activeTabId);
    },
  });
  registerCommand({
    id: "workbench.moveTabLeft",
    titleKey: "workbench.moveTabLeftCmd",
    category: "view",
    keybinding: "Alt+Shift+ArrowLeft",
    enabled: () => !compactNav && useWorkbench.getState().activeTabId !== HOME_TAB_ID,
    execute: () => {
      const wb = useWorkbench.getState();
      wb.moveTabBy(wb.activeTabId, -1);
    },
  });
  registerCommand({
    id: "workbench.moveTabRight",
    titleKey: "workbench.moveTabRightCmd",
    category: "view",
    keybinding: "Alt+Shift+ArrowRight",
    enabled: () => !compactNav && useWorkbench.getState().activeTabId !== HOME_TAB_ID,
    execute: () => {
      const wb = useWorkbench.getState();
      wb.moveTabBy(wb.activeTabId, 1);
    },
  });

  const ids = [
    ...enabledRoutes().map((view) => `view.${view.id}`),
    "file.open",
    "app.commandPalette",
    "app.globalSearch",
    "app.quickOmnibar",
    "app.lockNow",
    "workbench.toggleSplit",
    "workbench.nextTab",
    "workbench.prevTab",
    "workbench.swapSplit",
    "workbench.togglePinTab",
    "workbench.moveTabLeft",
    "workbench.moveTabRight",
  ];
  return () => ids.forEach((id) => unregisterCommand(id));
}
