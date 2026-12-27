/**
 * The reader's side panel: page jump, bookmarks, search hits and file info, or
 * the "ask this document" AI chat. Wide windows show it beside the pages; on
 * narrow windows, phones and in focus mode it opens as an overlay on demand.
 */
import { lazy, Suspense, useState, type ComponentProps } from "react";
import { BookmarkPlus, BookOpen, LayoutGrid, MessageSquareText, Paperclip, Sparkles, X } from "lucide-react";
import { Button, IconButton, Spinner } from "../../components/ui";
import { InfoStrip } from "../../components/files";
import { useT } from "../../lib/i18n";
import { clamp, fileBaseName, uid } from "../../lib/format";
import type { Navigate } from "../../lib/nav";
import { suggestOutput } from "../../lib/file-tokens";
import { useToasts } from "../../lib/store";
import { call } from "../../lib/typed-call";
import type { SearchResponse } from "../../lib/types";

// The AI chat and selection bar are their own chunks: the Reader route has a 12 KB gzip budget.
const ReaderAiPanel = lazy(() => import("./ReaderAiPanel").then((module) => ({ default: module.ReaderAiPanel })));
const ReaderAnnotationsTab = lazy(() =>
  import("./ReaderAnnotationsTab").then((module) => ({ default: module.ReaderAnnotationsTab })),
);
const ReaderAttachmentsTab = lazy(() =>
  import("./ReaderAttachmentsTab").then((module) => ({ default: module.ReaderAttachmentsTab })),
);
const ReaderThumbnailsTab = lazy(() =>
  import("./ReaderThumbnailsTab").then((module) => ({ default: module.ReaderThumbnailsTab })),
);
const LazyReaderQuickActions = lazy(() => import("./ReaderQuickActions"));
const LazyReaderSelectionBar = lazy(() => import("./ReaderSelectionBar"));
const LazyReaderSearchControls = lazy(() =>
  import("./ReaderViewControls").then((module) => ({ default: module.ReaderSearchControls })),
);
const LazyReaderViewControls = lazy(() =>
  import("./ReaderViewControls").then((module) => ({ default: module.ReaderViewControls })),
);

/** Lazy search match navigation & case toggle (keeps extra icons out of Reader chunk). */
export function ReaderSearchNav(props: ComponentProps<typeof LazyReaderSearchControls>) {
  return (
    <Suspense fallback={null}>
      <LazyReaderSearchControls {...props} />
    </Suspense>
  );
}

/** Lazy reading theme & view rotation buttons. */
export function ReaderViewToolbar(props: ComponentProps<typeof LazyReaderViewControls>) {
  return (
    <Suspense fallback={null}>
      <LazyReaderViewControls {...props} />
    </Suspense>
  );
}

/** Lazy floating toolbar for selected text in PDF Reader. */
export function ReaderSelectionBar(props: ComponentProps<typeof LazyReaderSelectionBar>) {
  return (
    <Suspense fallback={null}>
      <LazyReaderSelectionBar {...props} />
    </Suspense>
  );
}

/** Lazy toolbar handoff buttons so Annotate/PDF Studio icons stay outside the Reader chunk. */
export function ReaderQuickActions({ path, onNavigate }: { path: string; onNavigate?: Navigate }) {
  if (!onNavigate) return null;
  return (
    <Suspense fallback={null}>
      <LazyReaderQuickActions path={path} onNavigate={onNavigate} />
    </Suspense>
  );
}

export type ReaderSideTab = "thumbs" | "info" | "annotations" | "attachments" | "ai";

export function ReaderSidePanel({
  tab,
  onTab,
  open,
  onClose,
  focus,
  docId,
  path,
  password,
  pageCount,
  currentPage,
  scrollToPage,
  onNavigate,
  info,
  infoError,
  searchResult,
  activeMatchIndex,
  onSelectMatch,
  copiedPage,
  draftPrompt,
}: {
  tab: ReaderSideTab;
  onTab: (tab: ReaderSideTab) => void;
  /** Opened on demand (overlay below `xl`, and in focus mode). */
  open: boolean;
  onClose: () => void;
  focus: boolean;
  docId: string;
  path: string;
  password?: string;
  pageCount: number;
  currentPage: number;
  scrollToPage: (page: number) => void;
  onNavigate?: Navigate;
  info: ComponentProps<typeof InfoStrip>["info"];
  infoError: ComponentProps<typeof InfoStrip>["error"];
  searchResult: SearchResponse | null;
  activeMatchIndex?: number;
  onSelectMatch?: (index: number) => void;
  copiedPage: number | null;
  draftPrompt?: { id: number; text: string } | null;
}) {
  const t = useT();
  const [bookmarking, setBookmarking] = useState(false);
  // Mounted on first use, then kept mounted so the conversation survives.
  const [aiUsed, setAiUsed] = useState(tab === "ai");
  if (tab === "ai" && !aiUsed) setAiUsed(true);

  const bookmarkCurrentPage = async () => {
    if (bookmarking) return;
    setBookmarking(true);
    try {
      const existing = info?.outline ?? [];
      const title = t("reader.bookmarkTitle", { page: currentPage });
      const entries = [
        ...existing.map((e) => ({ title: e.title, page: e.page, depth: e.depth })),
        { title, page: currentPage, depth: 0 },
      ];
      const suggestion = await suggestOutput(path, "_bookmarked");
      const result = await call((c) =>
        c.pdfSetOutline({
          input: path,
          output: { path: suggestion.token || suggestion.path, overwrite: "unique_name" },
          entries,
          jobId: uid("bookmark"),
        }),
      );
      useToasts.getState().push({
        kind: "success",
        title: t("reader.bookmarkSaved", { name: fileBaseName(result.path || suggestion.path) }),
      });
    } catch {
      useToasts.getState().push({ kind: "error", title: t("reader.bookmarkFailed") });
    } finally {
      setBookmarking(false);
    }
  };

  return (
    <aside
      className={`shrink-0 border-l overflow-y-auto flex-col gap-3 p-3 ${
        open
          ? "flex absolute right-0 top-0 bottom-0 z-30 shadow-xl xl:static xl:shadow-none"
          : focus
            ? "hidden"
            : "hidden xl:flex"
      }`}
      style={{
        borderColor: "var(--border)",
        background: "var(--bg-soft)",
        width: tab === "ai" ? "min(360px, 100%)" : "min(310px, 100%)",
      }}
    >
      <div className="flex items-center gap-1" role="tablist">
        <button
          type="button"
          role="tab"
          aria-selected={tab === "thumbs"}
          title={t("reader.panelThumbs")}
          className={`btn btn-sm flex-1${tab === "thumbs" ? " btn-primary" : ""}`}
          onClick={() => onTab("thumbs")}
        >
          <LayoutGrid size={13} />
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={tab === "info"}
          className={`btn btn-sm flex-1${tab === "info" ? " btn-primary" : ""}`}
          onClick={() => onTab("info")}
        >
          <BookOpen size={13} /> {t("reader.panelInfo")}
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={tab === "annotations"}
          title={t("reader.panelNotes")}
          className={`btn btn-sm flex-1${tab === "annotations" ? " btn-primary" : ""}`}
          onClick={() => onTab("annotations")}
        >
          <MessageSquareText size={13} /> {t("reader.panelNotes")}
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={tab === "attachments"}
          title={t("reader.panelAttachments")}
          className={`btn btn-sm flex-1${tab === "attachments" ? " btn-primary" : ""}`}
          onClick={() => onTab("attachments")}
        >
          <Paperclip size={13} /> {t("reader.panelAttachments")}
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={tab === "ai"}
          className={`btn btn-sm flex-1${tab === "ai" ? " btn-primary" : ""}`}
          onClick={() => onTab("ai")}
        >
          <Sparkles size={13} /> {t("reader.aiAssistant")}
        </button>
        {open ? (
          <IconButton label={t("common.close")} onClick={() => onClose()}>
            <X size={14} />
          </IconButton>
        ) : null}
      </div>

      {tab === "thumbs" ? (
        <Suspense fallback={<Spinner size={14} />}>
          <ReaderThumbnailsTab
            path={path}
            pageCount={pageCount}
            currentPage={currentPage}
            onJumpToPage={scrollToPage}
          />
        </Suspense>
      ) : null}
      {aiUsed ? (
        <div className={tab === "ai" ? "flex flex-col flex-1 min-h-0" : "hidden"}>
          <Suspense fallback={<Spinner size={14} />}>
            <ReaderAiPanel
              key={docId}
              path={path}
              password={password}
              pageCount={pageCount}
              draftPrompt={draftPrompt}
              onJumpToPage={scrollToPage}
              onNavigate={onNavigate}
            />
          </Suspense>
        </div>
      ) : null}
      {tab === "annotations" ? (
        <Suspense fallback={<Spinner size={14} />}>
          <ReaderAnnotationsTab path={path} password={password} onJumpToPage={scrollToPage} onNavigate={onNavigate} />
        </Suspense>
      ) : null}
      {tab === "attachments" ? (
        <Suspense fallback={<Spinner size={14} />}>
          <ReaderAttachmentsTab path={path} password={password} />
        </Suspense>
      ) : null}
      {tab === "info" ? (
        <>
          <p className="group-label">{t("reader.jumpTo")}</p>
          <div className="flex items-center gap-2">
            <input
              className="input input-sm"
              type="number"
              min={1}
              max={Math.max(1, pageCount)}
              value={currentPage}
              onChange={(event) => {
                const next = clamp(Number(event.target.value) || 1, 1, Math.max(1, pageCount));
                scrollToPage(next);
              }}
            />
            <span className="text-xs muted shrink-0">/ {pageCount}</span>
          </div>

          <div className="flex items-center justify-between gap-2 mt-2">
            <p className="group-label">{t("reader.bookmarks")}</p>
            <Button
              size="sm"
              variant="ghost"
              icon={<BookmarkPlus size={12} />}
              disabled={bookmarking || pageCount === 0}
              onClick={() => void bookmarkCurrentPage()}
            >
              {t("reader.bookmarkHere")}
            </Button>
          </div>
          {info?.outline?.length ? (
            <div className="flex flex-col gap-0.5 max-h-[260px] overflow-y-auto">
              {info.outline.map((entry, index) => (
                <button
                  key={`${entry.title}-${index}`}
                  type="button"
                  className="text-left text-[12.5px] truncate px-2 py-1 rounded hover:bg-[var(--surface-2)] disabled:opacity-50"
                  style={{ paddingLeft: 8 + Math.min(entry.depth, 8) * 12 }}
                  disabled={entry.page < 1}
                  title={entry.title}
                  onClick={() => {
                    if (entry.page > 0) scrollToPage(entry.page);
                  }}
                >
                  {entry.title || t("reader.untitledBookmark")}
                  {entry.page > 0 ? <span className="muted text-xs"> · {entry.page}</span> : null}
                </button>
              ))}
            </div>
          ) : (
            <p className="text-xs muted">{t("reader.noBookmarks")}</p>
          )}

          <p className="group-label mt-2">{t("reader.search")}</p>
          {searchResult ? (
            searchResult.matches.length ? (
              <div className="flex flex-col gap-1.5">
                {searchResult.matches.slice(0, 80).map((match, index) => {
                  const isActive = index === activeMatchIndex;
                  return (
                    <button
                      key={`${match.page}-${index}`}
                      className="text-left card-soft px-2.5 py-2 text-[12.5px] hover:border-[var(--accent)]"
                      style={isActive ? { borderColor: "var(--accent)", background: "var(--surface-2)" } : undefined}
                      onClick={() => (onSelectMatch ? onSelectMatch(index) : scrollToPage(match.page))}
                      title={match.snippet}
                    >
                      <span className="badge badge-accent mr-2">{match.page}</span>
                      <span className="muted">{match.snippet || t("common.page")}</span>
                    </button>
                  );
                })}
              </div>
            ) : (
              <p className="text-xs muted">{t("reader.noMatches")}</p>
            )
          ) : (
            <p className="text-xs muted">{t("reader.searchPlaceholder")}</p>
          )}

          <div className="mt-auto pt-3">
            {info || infoError ? (
              <div className="card-soft p-3">
                <InfoStrip info={info} error={infoError} />
              </div>
            ) : null}
            {copiedPage ? (
              <p className="text-xs mt-2" style={{ color: "var(--ok)" }}>
                {t("reader.copied", { page: copiedPage })}
              </p>
            ) : null}
          </div>
        </>
      ) : null}
    </aside>
  );
}
