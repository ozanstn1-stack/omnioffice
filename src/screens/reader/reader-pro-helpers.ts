import { useEffect, useRef } from "react";
import { computeSpreadRows, type ReaderLayoutMode } from "../../lib/reader-search";
import { useRecent } from "../../lib/store";
import type { PageGeometry } from "../../lib/types";

/** Copies text to the clipboard with a fallback for restricted webviews. */
export async function copyText(value: string): Promise<boolean> {
  try {
    await navigator.clipboard.writeText(value);
    return true;
  } catch {
    try {
      const area = document.createElement("textarea");
      area.value = value;
      area.style.position = "fixed";
      area.style.opacity = "0";
      document.body.appendChild(area);
      area.select();
      const ok = document.execCommand("copy");
      area.remove();
      return ok;
    } catch {
      return false;
    }
  }
}

/** Computes spread/single row groupings, per-row pixel heights, and card width. */
export function computeReaderLayoutRows(
  geometries: readonly PageGeometry[],
  renderWidth: number,
  sideways: boolean,
  layoutMode: ReaderLayoutMode,
  coverAlone: boolean,
): { rows: number[][]; rowHeights: number[]; cardWidth: number } {
  const rows = computeSpreadRows(geometries.length, layoutMode, coverAlone);
  const spreadActive = layoutMode === "spread" && geometries.length > 1;
  const cardWidth = spreadActive ? Math.max(180, Math.floor((renderWidth - 20) / 2)) : renderWidth;
  const heightOf = (page: number) => {
    const g = geometries[page - 1];
    if (!g) return 0;
    const r = g.display_height_pt / Math.max(1, g.display_width_pt);
    return sideways ? Math.min(cardWidth, Math.round(cardWidth / Math.max(0.25, r))) : Math.round(cardWidth * r);
  };
  const rowHeights = rows.map((row) => row.reduce((max, page) => Math.max(max, heightOf(page)), 0));
  return { rows, rowHeights, cardWidth };
}

/**
 * Resumes the last-read page once per document open (unless `initialPage` was
 * explicitly requested) and debounces persisting `currentPage` to `recent.json`.
 */
export function useReaderPageMemory({
  docId,
  path,
  pageCount,
  currentPage,
  initialPage,
  scrollToPage,
  onResumed,
}: {
  docId: string;
  path: string | undefined;
  pageCount: number;
  currentPage: number;
  initialPage?: number;
  scrollToPage: (page: number) => void;
  onResumed: (page: number) => void;
}) {
  const resumedDocRef = useRef<string | null>(null);
  const capturedLastPageRef = useRef<{ docId: string; page: number } | null>(null);

  useEffect(() => {
    if (!path || capturedLastPageRef.current?.docId === docId) return;
    const entries = useRecent.getState().entries;
    const entry = Array.isArray(entries) ? entries.find((item) => item.token === path) : undefined;
    capturedLastPageRef.current = { docId, page: entry?.lastPage ?? 0 };
  }, [docId, path]);

  useEffect(() => {
    if (!path || pageCount <= 1 || initialPage) return;
    const target = capturedLastPageRef.current?.docId === docId ? capturedLastPageRef.current.page : 0;
    if (resumedDocRef.current === docId || target <= 1 || target > pageCount) return;
    resumedDocRef.current = docId;
    const timer = setTimeout(() => {
      scrollToPage(target);
      onResumed(target);
    }, 120);
    return () => clearTimeout(timer);
  }, [docId, initialPage, onResumed, pageCount, path, scrollToPage]);

  useEffect(() => {
    if (!path || pageCount <= 0 || currentPage < 1) return;
    const timer = setTimeout(() => {
      void useRecent.getState().setLastPage(path, currentPage);
    }, 600);
    return () => clearTimeout(timer);
  }, [currentPage, pageCount, path]);
}
