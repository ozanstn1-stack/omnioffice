import { beforeEach, describe, expect, it } from "vitest";
import { useWorkbench } from "./workbench-store";
import {
  BUILTIN_WORKSPACES,
  deleteWorkspace,
  exportWorkspacesJson,
  importWorkspacesJson,
  loadSavedWorkspaces,
  saveWorkspace,
  snapshotFromState,
  WORKSPACES_STORAGE_KEY,
} from "./workbench-workspaces";

describe("Workbench Workspaces", () => {
  beforeEach(() => {
    window.localStorage.removeItem(WORKSPACES_STORAGE_KEY);
    useWorkbench.getState().reset();
  });

  it("saves, exports, imports, deletes, and applies workspace snapshots", () => {
    const snap = snapshotFromState(
      "Legal Desk",
      [
        { id: "tab-home", screen: "home", files: [], pinned: true },
        { id: "tab-1", screen: "reader", files: ["a.pdf"] },
      ],
      "tab-1",
      "ai",
      ["a.pdf"],
      0.6,
    );
    expect(saveWorkspace(snap)).toHaveLength(1);
    const raw = exportWorkspacesJson();
    window.localStorage.removeItem(WORKSPACES_STORAGE_KEY);
    expect(loadSavedWorkspaces()).toHaveLength(0);
    expect(importWorkspacesJson(raw)).toHaveLength(1);

    const active = useWorkbench.getState().applyWorkspaceSnapshot({
      tabs: BUILTIN_WORKSPACES[0]!.tabs,
      activeIndex: 0,
      splitScreen: BUILTIN_WORKSPACES[0]!.splitScreen,
      splitFiles: [],
      splitRatio: BUILTIN_WORKSPACES[0]!.splitRatio,
    });
    expect(active.screen).toBe("reader");
    expect(useWorkbench.getState().splitScreen).toBe("ai");
    expect(deleteWorkspace(snap.id)).toHaveLength(0);
  });
});
