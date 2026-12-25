/** Computes printable page break pixel coordinates for Calc Page Break Preview overlay. */
import type { Sheet } from "../../lib/office-types";

const PT_TO_PX = 96 / 72;

const PAPER_PT: Record<number, [number, number]> = {
  9: [595.28, 841.89], // A4
  11: [419.53, 595.28], // A5
  8: [841.89, 1190.55], // A3
  1: [612, 792], // Letter
  5: [612, 1008], // Legal
};

export interface PageBreakResult {
  verticalPx: number[];
  horizontalPx: number[];
  pages: Array<{ left: number; top: number; label: string }>;
}

/** Finds vertical and horizontal page-break offsets from `sheet.print` and cumulative layout arrays. */
export function computePageBreaks(
  sheet: Sheet,
  colOffsets: number[],
  rowOffsets: number[],
  totalWidthPx: number,
  totalHeightPx: number,
): PageBreakResult {
  const setup = sheet.print;
  const base = PAPER_PT[setup?.paperSize ?? 9] ?? PAPER_PT[9]!;
  const landscape = Boolean(setup?.landscape);
  const pageW = landscape ? base[1] : base[0];
  const pageH = landscape ? base[0] : base[1];

  const marginLeft = (setup?.marginLeft ?? 0.5) * 72;
  const marginRight = (setup?.marginRight ?? 0.5) * 72;
  const marginTop = (setup?.marginTop ?? 0.5) * 72;
  const marginBottom = (setup?.marginBottom ?? 0.5) * 72;
  const scale = Math.max(0.2, Math.min(4, (setup?.scale ?? 100) / 100));

  const printableW = Math.max(120, ((pageW - marginLeft - marginRight) * PT_TO_PX) / scale);
  const printableH = Math.max(120, ((pageH - marginTop - marginBottom) * PT_TO_PX) / scale);

  const verticalPx = snapBreaks(colOffsets, printableW, totalWidthPx);
  const horizontalPx = snapBreaks(rowOffsets, printableH, totalHeightPx);

  const xStops = [0, ...verticalPx];
  const yStops = [0, ...horizontalPx];
  const pages: Array<{ left: number; top: number; label: string }> = [];
  let pageNum = 1;
  for (let yi = 0; yi < yStops.length; yi += 1) {
    for (let xi = 0; xi < xStops.length; xi += 1) {
      if (pages.length >= 64) break;
      pages.push({ left: xStops[xi]!, top: yStops[yi]!, label: `P${pageNum}` });
      pageNum += 1;
    }
  }
  return { verticalPx, horizontalPx, pages };
}

function snapBreaks(offsets: number[], span: number, total: number): number[] {
  const breaks: number[] = [];
  if (total <= span) return breaks;
  let nextLimit = span;
  while (nextLimit < total && breaks.length < 32) {
    let chosen = nextLimit;
    for (let i = offsets.length - 1; i >= 0; i -= 1) {
      const off = offsets[i]!;
      if (off <= nextLimit && off > (breaks[breaks.length - 1] ?? 0)) {
        chosen = off;
        break;
      }
    }
    if (chosen <= (breaks[breaks.length - 1] ?? 0)) chosen = nextLimit;
    breaks.push(chosen);
    nextLimit = chosen + span;
  }
  return breaks;
}
