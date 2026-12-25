import { lazy, Suspense, type ReactNode } from "react";
import { Toasts } from "./toasts";
import { useT } from "../lib/i18n";
import { useDataLossPrompt, useFileConflictPrompt } from "../lib/prompt-stores";
import { usePrivacyLock } from "../lib/privacy-lock";
import { useOverwritePrompt, usePasswordPrompt } from "../lib/store";
import type { RecentEntry } from "../lib/types";
import type { ScreenId } from "../lib/nav";

// The palette, global search and prompt dialogs load on first open so the
// entry chunk does not carry `files.tsx`, `compatibility.tsx` or command lists.
const CommandPalette = lazy(() => import("./command-palette").then((m) => ({ default: m.CommandPalette })));
const GlobalSearch = lazy(() => import("./command-palette").then((m) => ({ default: m.GlobalSearch })));
const PrivacyLockOverlay = lazy(() =>
  import("./privacy-lock-overlay").then((m) => ({ default: m.PrivacyLockOverlay })),
);
const OverwriteDialog = lazy(() => import("./prompt-dialogs").then((m) => ({ default: m.OverwriteDialog })));
const PasswordDialog = lazy(() => import("./prompt-dialogs").then((m) => ({ default: m.PasswordDialog })));
const DataLossDialogHost = lazy(() => import("./data-loss-dialog").then((m) => ({ default: m.DataLossDialogHost })));
const FileConflictDialogHost = lazy(() =>
  import("./file-conflict-dialog").then((m) => ({ default: m.FileConflictDialogHost })),
);

/**
 * Everything the app layers over the current screen, rendered once for the
 * phone shell and once for the desktop shell (they used to repeat it): toasts,
 * the background-jobs live region, the overwrite / password / data-loss /
 * file-conflict dialogs (one global host each, so the compatibility gate also
 * covers the converter outside the office workspace), the command palette
 * and global search. `presend` is the pre-send dialog slot shared by both
 * the desktop and phone shells, kept between the overwrite and password
 * dialogs.
 */
export function GlobalOverlays({
  screen,
  backgroundJobs,
  paletteOpen,
  onClosePalette,
  searchOpen,
  onCloseSearch,
  onNavigate,
  onOpenPath,
  onOpenRecent,
  presend,
}: {
  screen: ScreenId;
  backgroundJobs: number;
  paletteOpen: boolean;
  onClosePalette: () => void;
  searchOpen: boolean;
  onCloseSearch: () => void;
  onNavigate: (screen: string) => void;
  onOpenPath: (path: string) => void;
  onOpenRecent: (entry: RecentEntry) => void;
  presend?: ReactNode;
}) {
  const t = useT();
  const locked = usePrivacyLock((s) => s.locked);
  const lockEnabled = usePrivacyLock((s) => s.status.enabled);
  const vaultOnly = usePrivacyLock((s) => s.status.vaultOnly);
  const hasOverwrite = useOverwritePrompt((s) => s.prompt !== null);
  const hasPassword = usePasswordPrompt((s) => s.request !== null);
  const hasDataLoss = useDataLossPrompt((s) => s.request !== null);
  const hasFileConflict = useFileConflictPrompt((s) => s.request !== null);
  const showLock = lockEnabled && locked && (!vaultOnly || screen === "vault");
  return (
    <>
      <Toasts />
      <div className="sr-only" role="status" aria-live="polite">
        {backgroundJobs > 0 ? t("jobs.runningCount", { count: backgroundJobs }) : ""}
      </div>
      <Suspense fallback={null}>{hasOverwrite ? <OverwriteDialog /> : null}</Suspense>
      {presend}
      <Suspense fallback={null}>{hasPassword ? <PasswordDialog /> : null}</Suspense>
      <Suspense fallback={null}>{hasDataLoss ? <DataLossDialogHost /> : null}</Suspense>
      <Suspense fallback={null}>{hasFileConflict ? <FileConflictDialogHost /> : null}</Suspense>
      <Suspense fallback={null}>
        {showLock ? <PrivacyLockOverlay /> : null}
        {paletteOpen ? (
          <CommandPalette open onClose={onClosePalette} context={{ screen }} onNavigate={onNavigate} />
        ) : null}
        {searchOpen ? (
          <GlobalSearch
            open
            onClose={onCloseSearch}
            onOpenPath={onOpenPath}
            onOpenRecent={onOpenRecent}
            onNavigate={onNavigate}
          />
        ) : null}
      </Suspense>
    </>
  );
}
