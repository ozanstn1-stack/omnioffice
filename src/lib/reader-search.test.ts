import { describe, expect, it } from "vitest";
import type { TextRunInfo } from "./api";
import {
  computeSpreadRows,
  nextReaderTheme,
  readerPageFilter,
  rotateReaderView,
  searchHighlightBoxes,
  stepMatchIndex,
} from "./reader-search";

const pageGeom = { display_width_pt: 500, display_height_pt: 800 };

function makeRun(text: string, x: number, y: number, widthPt: number, index = 0): TextRunInfo {
  return {
    page: 1,
    index,
    text,
    font: "F1",
    fontSizePt: 12,
    x,
    y,
    widthPt,
    renderMode: 0,
    editable: true,
    note: null,
  };
}

describe("reader search highlights and reading view helpers", () => {
  it("computes proportional on-page highlight boxes including Turkish case-insensitive and multi-run matches", () => {
    const runs = [makeRun("İstanbul", 50, 700, 80, 0), makeRun("Raporu", 136, 700, 60, 1)];

    // Turkish uppercase İ matches lowercase "istanbul" with 1:1 offset mapping.
    const turkishHits = searchHighlightBoxes(runs, pageGeom, 1000, "istanbul", false);
    expect(turkishHits).toHaveLength(1);
    expect(turkishHits[0]!.left).toBeCloseTo(100, 2);
    expect(turkishHits[0]!.width).toBeCloseTo(160, 2);
    expect(turkishHits[0]!.matchIndex).toBe(0);

    // Case-sensitive skips mismatched case.
    expect(searchHighlightBoxes(runs, pageGeom, 1000, "istanbul", true)).toHaveLength(0);
    expect(searchHighlightBoxes(runs, pageGeom, 1000, "İstanbul", true)).toHaveLength(1);

    // Multi-run phrase spans the adjacent runs with a synthesized space gap.
    const multiRun = searchHighlightBoxes(runs, pageGeom, 1000, "bul Rap", true);
    expect(multiRun).toHaveLength(2);
    expect(multiRun[0]!.matchIndex).toBe(0);
    expect(multiRun[1]!.matchIndex).toBe(0);
    // "bul" is chars 5..8 of "İstanbul" (8 chars, width 80pt) -> x = 50 + 50 = 100pt -> 200px at 2x scale.
    expect(multiRun[0]!.left).toBeCloseTo(200, 2);
    expect(multiRun[0]!.width).toBeCloseTo(60, 2);
    // "Rap" is chars 0..3 of "Raporu" (6 chars, width 60pt) -> x = 136pt -> 272px at 2x scale, width 60px.
    expect(multiRun[1]!.left).toBeCloseTo(272, 2);
    expect(multiRun[1]!.width).toBeCloseTo(60, 2);
  });

  it("cycles reader themes, view rotations, and wrapping match indices", () => {
    expect(nextReaderTheme("paper")).toBe("sepia");
    expect(nextReaderTheme("sepia")).toBe("night");
    expect(nextReaderTheme("night")).toBe("paper");

    expect(readerPageFilter("paper")).toBeUndefined();
    expect(readerPageFilter("sepia")).toContain("sepia");
    expect(readerPageFilter("night")).toContain("invert");

    expect(rotateReaderView(0, 90)).toBe(90);
    expect(rotateReaderView(90, 90)).toBe(180);
    expect(rotateReaderView(270, 90)).toBe(0);
    expect(rotateReaderView(0, -90)).toBe(270);

    expect(stepMatchIndex(0, 3, 1)).toBe(1);
    expect(stepMatchIndex(2, 3, 1)).toBe(0);
    expect(stepMatchIndex(0, 3, -1)).toBe(2);
    expect(stepMatchIndex(0, 0, 1)).toBe(0);
  });

  it("groups pages into single or two-page spread rows with optional cover page", () => {
    expect(computeSpreadRows(0, "spread", true)).toEqual([]);
    expect(computeSpreadRows(1, "spread", true)).toEqual([[1]]);
    expect(computeSpreadRows(4, "single", true)).toEqual([[1], [2], [3], [4]]);
    expect(computeSpreadRows(5, "spread", true)).toEqual([[1], [2, 3], [4, 5]]);
    expect(computeSpreadRows(5, "spread", false)).toEqual([[1, 2], [3, 4], [5]]);
  });
});
