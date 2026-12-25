import { useState } from "react";
import { LayoutGrid, Save, Trash2 } from "lucide-react";
import { useT } from "../lib/i18n";
import { useWorkbench, type WorkbenchTab } from "../lib/workbench-store";
import {
  BUILTIN_WORKSPACES,
  deleteWorkspace,
  loadSavedWorkspaces,
  saveWorkspace,
  snapshotFromState,
  type SavedWorkspace,
} from "../lib/workbench-workspaces";

export function WorkspacesPopover({
  onApply,
  onClose,
}: {
  onApply: (tab: WorkbenchTab) => void;
  onClose: () => void;
}) {
  const t = useT();
  const [saved, setSaved] = useState<SavedWorkspace[]>(() => loadSavedWorkspaces());
  const [name, setName] = useState("");
  const tabs = useWorkbench((s) => s.tabs);
  const activeTabId = useWorkbench((s) => s.activeTabId);
  const splitScreen = useWorkbench((s) => s.splitScreen);
  const splitFiles = useWorkbench((s) => s.splitFiles);
  const splitRatio = useWorkbench((s) => s.splitRatio);
  const applyWorkspaceSnapshot = useWorkbench((s) => s.applyWorkspaceSnapshot);

  const apply = (ws: SavedWorkspace) => {
    const active = applyWorkspaceSnapshot({
      tabs: ws.tabs,
      activeIndex: ws.activeIndex,
      splitScreen: ws.splitScreen,
      splitFiles: ws.splitFiles,
      splitRatio: ws.splitRatio,
    });
    onApply(active);
    onClose();
  };

  const handleSave = () => {
    const trimmed = name.trim();
    if (!trimmed) return;
    const ws = snapshotFromState(trimmed, tabs, activeTabId, splitScreen, splitFiles, splitRatio);
    setSaved(saveWorkspace(ws));
    setName("");
  };

  return (
    <div
      className="card"
      role="dialog"
      data-testid="workspaces-popover"
      style={{
        position: "absolute",
        right: 8,
        top: 42,
        width: 280,
        zIndex: 80,
        padding: 12,
        display: "flex",
        flexDirection: "column",
        gap: 10,
      }}
    >
      <div className="flex items-center gap-2 text-xs font-semibold">
        <LayoutGrid size={14} style={{ color: "var(--accent)" }} />
        <span>{t("workbench.workspaces")}</span>
      </div>

      <div className="flex gap-1.5">
        <input
          className="input input-sm flex-1 min-w-0"
          value={name}
          onChange={(e) => setName(e.target.value)}
          placeholder={t("workbench.workspacePlaceholder")}
          onKeyDown={(e) => {
            if (e.key === "Enter") handleSave();
          }}
        />
        <button type="button" className="btn btn-primary btn-sm" onClick={handleSave} disabled={!name.trim()}>
          <Save size={12} /> {t("workbench.workspaceSave")}
        </button>
      </div>

      <div className="flex flex-col gap-1">
        {BUILTIN_WORKSPACES.map((ws) => (
          <button
            key={ws.id}
            type="button"
            className="btn btn-soft btn-sm justify-start"
            onClick={() => apply(ws)}
          >
            {t(ws.name)}
          </button>
        ))}
      </div>

      {saved.length > 0 ? (
        <div className="flex flex-col gap-1 pt-1" style={{ borderTop: "1px solid var(--border)" }}>
          {saved.map((ws) => (
            <div key={ws.id} className="flex items-center gap-1">
              <button
                type="button"
                className="btn btn-ghost btn-sm flex-1 justify-start truncate"
                onClick={() => apply(ws)}
              >
                {ws.name}
              </button>
              <button
                type="button"
                className="icon-btn"
                aria-label={t("workbench.workspaceDelete")}
                onClick={() => setSaved(deleteWorkspace(ws.id))}
              >
                <Trash2 size={12} />
              </button>
            </div>
          ))}
        </div>
      ) : (
        <p className="text-xs muted">{t("workbench.workspaceEmpty")}</p>
      )}
    </div>
  );
}
