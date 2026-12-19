import { useEffect, useRef, useState, type KeyboardEvent as ReactKeyboardEvent } from "react";
import { Columns2 } from "lucide-react";
import { useT } from "../lib/i18n";
import type { ScreenId } from "../lib/nav";
import type { WorkbenchTab } from "../lib/workbench-store";

export const SPLIT_CHOICES: readonly ScreenId[] = [
  "ai",
  "reader",
  "office",
  "notes",
  "compare",
  "vault",
  "pdfStudio",
  "tools",
];

export function tabMoveBounds(tabs: readonly WorkbenchTab[], index: number, pinned: boolean) {
  return {
    canMoveLeft: index > 1 && Boolean(tabs[index - 1]?.pinned) === pinned,
    canMoveRight: index >= 1 && index < tabs.length - 1 && Boolean(tabs[index + 1]?.pinned) === pinned,
  };
}

export function handleWorkbenchTabKeyDown(
  event: ReactKeyboardEvent<HTMLElement>,
  tab: WorkbenchTab,
  onActivate: (t: WorkbenchTab) => void,
  onMove: (id: string, delta: -1 | 1) => void,
  onMenu: (pos: { tabId: string; x: number; y: number }) => void,
) {
  if (event.key === "Enter" || event.key === " ") {
    event.preventDefault();
    onActivate(tab);
  } else if (event.altKey && event.shiftKey && (event.key === "ArrowLeft" || event.key === "ArrowRight")) {
    event.preventDefault();
    onMove(tab.id, event.key === "ArrowLeft" ? -1 : 1);
  } else if (event.key === "ContextMenu" || (event.shiftKey && event.key === "F10")) {
    event.preventDefault();
    const rect = event.currentTarget.getBoundingClientRect();
    onMenu({ tabId: tab.id, x: Math.round(rect.left), y: Math.round(rect.bottom + 4) });
  }
}

export interface SplitPreset {
  id: "pdf-ai" | "pdf-writer" | "office-vault";
  labelKey: string;
  main: ScreenId;
  split: ScreenId;
}

export const SPLIT_PRESETS: readonly SplitPreset[] = [
  { id: "pdf-ai", labelKey: "workbench.presetPdfAi", main: "reader", split: "ai" },
  { id: "pdf-writer", labelKey: "workbench.presetPdfWriter", main: "reader", split: "office" },
  { id: "office-vault", labelKey: "workbench.presetOfficeVault", main: "office", split: "vault" },
];

export function WorkbenchSplitPresets({ onApply }: { onApply: (main: ScreenId, split: ScreenId) => void }) {
  const t = useT();
  const [open, setOpen] = useState(false);
  const rootRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!open) return;
    const onDown = (event: PointerEvent) => {
      if (rootRef.current && !rootRef.current.contains(event.target as Node)) setOpen(false);
    };
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") setOpen(false);
    };
    window.addEventListener("pointerdown", onDown);
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("pointerdown", onDown);
      window.removeEventListener("keydown", onKey);
    };
  }, [open]);

  return (
    <div ref={rootRef} className="relative">
      <button
        type="button"
        className="workbench-split-btn"
        aria-haspopup="menu"
        aria-expanded={open}
        title={t("workbench.splitPresets")}
        aria-label={t("workbench.splitPresets")}
        onClick={() => setOpen((v) => !v)}
      >
        <Columns2 size={14} aria-hidden />
      </button>
      {open ? (
        <div
          role="menu"
          aria-label={t("workbench.splitPresets")}
          className="workbench-tab-menu fade-in"
          style={{ right: 0, top: "calc(100% + 4px)" }}
        >
          {SPLIT_PRESETS.map((preset) => (
            <button
              key={preset.id}
              type="button"
              role="menuitem"
              className="workbench-tab-menu-item"
              onClick={() => {
                onApply(preset.main, preset.split);
                setOpen(false);
              }}
            >
              <span>{t(preset.labelKey)}</span>
            </button>
          ))}
        </div>
      ) : null}
    </div>
  );
}
