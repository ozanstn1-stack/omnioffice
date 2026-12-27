/** Lazy thumbnails & local bookmarks rail tab for PDF Reader. */
import { useMemo, useState } from "react";
import { Bookmark, BookmarkPlus, Trash2 } from "lucide-react";
import { useT } from "../../lib/i18n";

const MAX_BOOKMARKS = 50;
const STORAGE_PREFIX = "omnioffice:reader-bookmarks:v1:";

export interface ReaderBookmarkEntry {
  page: number;
  label: string;
}

export function bookmarkStorageKey(path: string, pageCount: number): string {
  const leaf = path.split(/[\\/]/).pop() ?? path;
  return `${STORAGE_PREFIX}${leaf}::${pageCount}`;
}

export function loadReaderBookmarks(path: string, pageCount: number): ReaderBookmarkEntry[] {
  try {
    const raw = localStorage.getItem(bookmarkStorageKey(path, pageCount));
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    return parsed
      .filter((item): item is ReaderBookmarkEntry => typeof item?.page === "number" && typeof item?.label === "string")
      .slice(0, MAX_BOOKMARKS);
  } catch {
    return [];
  }
}

export function saveReaderBookmarks(path: string, pageCount: number, items: ReaderBookmarkEntry[]): void {
  try {
    localStorage.setItem(bookmarkStorageKey(path, pageCount), JSON.stringify(items.slice(0, MAX_BOOKMARKS)));
  } catch {
    // Ignore storage quota failures on restricted environments.
  }
}

export function ReaderThumbnailsTab({
  path,
  pageCount,
  currentPage,
  onJumpToPage,
}: {
  path: string;
  pageCount: number;
  currentPage: number;
  onJumpToPage: (page: number) => void;
}) {
  const t = useT();
  const docKey = `${path}::${pageCount}`;
  const [stored, setStored] = useState<{ key: string; items: ReaderBookmarkEntry[] }>(() => ({
    key: docKey,
    items: loadReaderBookmarks(path, pageCount),
  }));
  const bookmarks = stored.key === docKey ? stored.items : loadReaderBookmarks(path, pageCount);

  const hasCurrent = bookmarks.some((item) => item.page === currentPage);
  const pages = useMemo(
    () => Array.from({ length: Math.min(Math.max(0, pageCount), 400) }, (_, idx) => idx + 1),
    [pageCount],
  );

  const toggleCurrentBookmark = () => {
    const next = hasCurrent
      ? bookmarks.filter((item) => item.page !== currentPage)
      : [...bookmarks, { page: currentPage, label: `${t("common.page")} ${currentPage}` }]
          .sort((a, b) => a.page - b.page)
          .slice(0, MAX_BOOKMARKS);
    setStored({ key: docKey, items: next });
    saveReaderBookmarks(path, pageCount, next);
  };

  const removeBookmark = (page: number) => {
    const next = bookmarks.filter((item) => item.page !== page);
    setStored({ key: docKey, items: next });
    saveReaderBookmarks(path, pageCount, next);
  };

  return (
    <div className="flex flex-col gap-3">
      <div className="flex items-center justify-between gap-2">
        <p className="group-label">{t("reader.myBookmarks")}</p>
        <button type="button" className="btn btn-sm btn-soft" onClick={toggleCurrentBookmark}>
          {hasCurrent ? <Bookmark size={13} /> : <BookmarkPlus size={13} />}
          {hasCurrent ? t("reader.removeBookmark") : t("reader.addBookmark")}
        </button>
      </div>
      {bookmarks.length > 0 ? (
        <ul className="flex flex-col gap-1">
          {bookmarks.map((item) => (
            <li key={item.page} className="flex items-center gap-1">
              <button
                type="button"
                className={`btn btn-sm flex-1 justify-start${item.page === currentPage ? " btn-primary" : " btn-soft"}`}
                onClick={() => onJumpToPage(item.page)}
              >
                <Bookmark size={12} /> {item.label}
              </button>
              <button
                type="button"
                className="icon-btn"
                aria-label={t("reader.removeBookmark")}
                onClick={() => removeBookmark(item.page)}
              >
                <Trash2 size={12} />
              </button>
            </li>
          ))}
        </ul>
      ) : (
        <p className="text-xs muted">{t("reader.noLocalBookmarks")}</p>
      )}

      <p className="group-label mt-1">{t("reader.pagesRail")}</p>
      <div className="grid grid-cols-3 gap-1.5">
        {pages.map((page) => {
          const active = page === currentPage;
          const marked = bookmarks.some((item) => item.page === page);
          return (
            <button
              key={page}
              type="button"
              onClick={() => onJumpToPage(page)}
              className="flex flex-col items-center justify-center rounded border py-2.5 text-xs font-medium relative"
              style={{
                borderColor: active ? "var(--accent)" : "var(--border)",
                background: active ? "var(--accent-soft, rgba(37,99,235,0.12))" : "var(--bg)",
              }}
              aria-current={active ? "page" : undefined}
            >
              {marked ? (
                <Bookmark size={10} className="absolute top-1 right-1" style={{ color: "var(--accent)" }} />
              ) : null}
              <span className="mono">{page}</span>
            </button>
          );
        })}
      </div>
    </div>
  );
}
