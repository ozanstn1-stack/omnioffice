import type { Annotation } from "./types";

export const QUICK_HIGHLIGHT_COLORS = ["#FDE047", "#86EFAC", "#F9A8D4", "#93C5FD"] as const;

export interface ClientRectLike {
  left: number;
  top: number;
  width: number;
  height: number;
}

/** Merges adjacent/overlapping rects that lie on the same text line (within 4 px). */
function mergeLineRects(rects: ClientRectLike[]): ClientRectLike[] {
  const sorted = [...rects].sort((a, b) => (Math.abs(a.top - b.top) <= 4 ? a.left - b.left : a.top - b.top));
  const merged: ClientRectLike[] = [];
  for (const rect of sorted) {
    const last = merged[merged.length - 1];
    if (
      last &&
      Math.abs(rect.top - last.top) <= 4 &&
      Math.abs(rect.top + rect.height - (last.top + last.height)) <= 6 &&
      rect.left <= last.left + last.width + 6
    ) {
      const right = Math.max(last.left + last.width, rect.left + rect.width);
      const bottom = Math.max(last.top + last.height, rect.top + rect.height);
      const top = Math.min(last.top, rect.top);
      const left = Math.min(last.left, rect.left);
      last.left = left;
      last.top = top;
      last.width = right - left;
      last.height = bottom - top;
    } else {
      merged.push({ ...rect });
    }
  }
  return merged;
}

/**
 * Converts DOM selection client rects into PDF display-space highlight
 * annotations (origin at top-left of the visible page, measured in PDF points).
 */
export type QuickAnnotateKind = "highlight" | "underline" | "strike" | "note";

export function selectionRectsToPdfAnnotations({
  page,
  pageRect,
  clientRects,
  geometry,
  color,
  opacity = 0.35,
  kind = "highlight",
  text = "",
}: {
  page: number;
  pageRect: ClientRectLike;
  clientRects: readonly ClientRectLike[];
  geometry: { display_width_pt: number; display_height_pt: number };
  color: string;
  opacity?: number;
  kind?: QuickAnnotateKind;
  text?: string;
}): Annotation[] {
  if (pageRect.width < 1 || pageRect.height < 1 || geometry.display_width_pt < 1 || geometry.display_height_pt < 1) {
    return [];
  }
  const clipped: ClientRectLike[] = [];
  const pageRight = pageRect.left + pageRect.width;
  const pageBottom = pageRect.top + pageRect.height;
  for (const rect of clientRects) {
    const left = Math.max(pageRect.left, rect.left);
    const top = Math.max(pageRect.top, rect.top);
    const right = Math.min(pageRight, rect.left + rect.width);
    const bottom = Math.min(pageBottom, rect.top + rect.height);
    const width = right - left;
    const height = bottom - top;
    if (width >= 2 && height >= 2) {
      clipped.push({ left, top, width, height });
    }
  }
  const scaleX = geometry.display_width_pt / pageRect.width;
  const scaleY = geometry.display_height_pt / pageRect.height;
  const rects = mergeLineRects(clipped);
  if (kind === "note" && rects.length > 0) {
    const first = rects[0];
    return [
      {
        kind: "note",
        page,
        x: Number(((first.left - pageRect.left) * scaleX).toFixed(2)),
        y: Number(((first.top - pageRect.top) * scaleY).toFixed(2)),
        w: 22,
        h: 22,
        text,
        font_size_pt: 12,
        bold: false,
        color,
        opacity: 1,
        image_path: null,
        line_width_pt: 1,
        x2: null,
        y2: null,
      },
    ];
  }
  return rects.map((rect) => ({
    kind,
    page,
    x: Number(((rect.left - pageRect.left) * scaleX).toFixed(2)),
    y: Number(((rect.top - pageRect.top) * scaleY).toFixed(2)),
    w: Number((rect.width * scaleX).toFixed(2)),
    h: Number((rect.height * scaleY).toFixed(2)),
    text,
    font_size_pt: 12,
    bold: false,
    color,
    opacity: kind === "highlight" ? opacity : 0.9,
    image_path: null,
    line_width_pt: 1.5,
    x2: null,
    y2: null,
  }));
}
