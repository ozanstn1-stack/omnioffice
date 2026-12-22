import type { TextRunInfo } from "./api";
import type { TextLayerGeometry } from "./reader-text";

export type ReaderTheme = "paper" | "sepia" | "night";
export type ReaderRotation = 0 | 90 | 180 | 270;
export type ReaderLayoutMode = "single" | "spread";
export type ReaderScrollMode = "continuous" | "paged";

export interface SearchHighlightBox {
  left: number;
  top: number;
  width: number;
  height: number;
  matchIndex: number;
}

/**
 * Single-code-unit lowercase normalization so string offsets match `run.text`
 * 1:1 even when Turkish `İ` (`U+0130`) would otherwise expand into `"i\u0307"`.
 */
function normalizeSearchText(value: string, matchCase: boolean): string {
  if (matchCase) return value;
  let out = "";
  for (let i = 0; i < value.length; i += 1) {
    const ch = value[i]!;
    if (ch === "\u0130") {
      out += "i";
    } else {
      const lower = ch.toLowerCase();
      out += lower.length === 1 ? lower : lower[0]!;
    }
  }
  return out;
}

interface LineSegment {
  run: TextRunInfo;
  start: number;
  end: number;
}

/**
 * Computes CSS-pixel highlight boxes over `runs` for all occurrences of `query`
 * on the page, matching single-run and multi-run wrapped/kerned sequences.
 */
export function searchHighlightBoxes(
  runs: readonly TextRunInfo[],
  geometry: TextLayerGeometry,
  cssWidth: number,
  query: string,
  matchCase: boolean,
): SearchHighlightBox[] {
  const trimmed = query.trim();
  if (!trimmed || runs.length === 0) return [];
  const needle = normalizeSearchText(trimmed, matchCase);
  if (!needle) return [];

  const widthPt = geometry.display_width_pt || 1;
  const heightPt = geometry.display_height_pt || 1;
  const scale = cssWidth / widthPt;

  const lines: TextRunInfo[][] = [];
  for (const run of runs) {
    if (!run.text) continue;
    const current = lines[lines.length - 1];
    const prev = current?.[current.length - 1];
    if (prev && prev.page === run.page && Math.abs(run.y - prev.y) <= Math.max(2, run.fontSizePt * 0.45)) {
      current.push(run);
    } else {
      lines.push([run]);
    }
  }

  const boxes: SearchHighlightBox[] = [];
  let matchIndex = 0;
  for (const lineRuns of lines) {
    let lineText = "";
    const segments: LineSegment[] = [];
    let prevEnd: number | null = null;
    for (const run of lineRuns) {
      if (prevEnd !== null && run.x - prevEnd > Math.max(1, run.fontSizePt * 0.25)) {
        lineText += " ";
      }
      const start = lineText.length;
      lineText += run.text;
      segments.push({ run, start, end: lineText.length });
      prevEnd = run.x + Math.max(0, run.widthPt);
    }
    const hay = normalizeSearchText(lineText, matchCase);
    let from = 0;
    while (from <= hay.length - needle.length) {
      const hitAt = hay.indexOf(needle, from);
      if (hitAt < 0) break;
      const hitEnd = hitAt + needle.length;
      for (const seg of segments) {
        if (seg.end <= hitAt) continue;
        if (seg.start >= hitEnd) break;
        const overlapStart = Math.max(hitAt, seg.start) - seg.start;
        const overlapEnd = Math.min(hitEnd, seg.end) - seg.start;
        const totalChars = Math.max(1, seg.run.text.length);
        const runWidthPt = Math.max(1, seg.run.widthPt);
        const leftPt = seg.run.x + (overlapStart / totalChars) * runWidthPt;
        const boxWidthPt = Math.max(2, ((overlapEnd - overlapStart) / totalChars) * runWidthPt);
        const sizePt = Math.max(1, seg.run.fontSizePt);
        boxes.push({
          left: leftPt * scale,
          top: (heightPt - seg.run.y - sizePt) * scale,
          width: boxWidthPt * scale,
          height: sizePt * scale,
          matchIndex,
        });
      }
      matchIndex += 1;
      from = hitAt + Math.max(1, needle.length);
    }
  }
  return boxes;
}

export function nextReaderTheme(theme: ReaderTheme): ReaderTheme {
  if (theme === "paper") return "sepia";
  if (theme === "sepia") return "night";
  return "paper";
}

export function readerPageFilter(theme: ReaderTheme): string | undefined {
  if (theme === "sepia") return "sepia(0.32) contrast(0.96) brightness(0.97)";
  if (theme === "night") return "invert(0.88) hue-rotate(180deg) contrast(0.95)";
  return undefined;
}

export function rotateReaderView(current: ReaderRotation, delta: 90 | -90): ReaderRotation {
  return ((current + delta + 360) % 360) as ReaderRotation;
}

export function stepMatchIndex(current: number, total: number, delta: 1 | -1): number {
  if (total <= 0) return 0;
  return (((current + delta) % total) + total) % total;
}

/** Groups 1-based page numbers into single or two-page spread rows. */
export function computeSpreadRows(pageCount: number, mode: ReaderLayoutMode, coverAlone: boolean): number[][] {
  if (pageCount <= 0) return [];
  if (mode === "single" || pageCount === 1) {
    return Array.from({ length: pageCount }, (_, i) => [i + 1]);
  }
  const rows: number[][] = [];
  let page = 1;
  if (coverAlone) {
    rows.push([1]);
    page = 2;
  }
  while (page <= pageCount) {
    if (page + 1 <= pageCount) {
      rows.push([page, page + 1]);
      page += 2;
    } else {
      rows.push([page]);
      page += 1;
    }
  }
  return rows;
}
