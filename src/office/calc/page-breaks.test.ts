import { describe, expect, it } from "vitest";
import { defaultPrintSettings, newWorkbook } from "../../lib/office-types";
import { computePageBreaks } from "./page-breaks";

describe("Calc page breaks preview", () => {
  it("computes vertical and horizontal page breaks from print settings", () => {
    const wb = newWorkbook("Test");
    const sheet = wb.sheets[0]!;
    sheet.print = {
      ...defaultPrintSettings(),
      paperSize: 9,
      landscape: false,
      scale: 100,
      marginTop: 0.5,
      marginBottom: 0.5,
      marginLeft: 0.5,
      marginRight: 0.5,
    };
    const colOffsets = Array.from({ length: 20 }, (_, i) => (i + 1) * 100);
    const rowOffsets = Array.from({ length: 80 }, (_, i) => (i + 1) * 24);
    const res = computePageBreaks(sheet, colOffsets, rowOffsets, 2000, 1920);
    expect(res.verticalPx.length).toBeGreaterThanOrEqual(2);
    expect(res.horizontalPx.length).toBeGreaterThanOrEqual(1);
    expect(res.pages[0]!.label).toBe("P1");
    expect(res.verticalPx[0]!).toBeLessThanOrEqual(700);
  });
});
