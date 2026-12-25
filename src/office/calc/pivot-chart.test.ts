import { describe, expect, it } from "vitest";
import { newWorkbook, type PivotTable } from "../../lib/office-types";
import { pivotToChartPlacement } from "./pivot-chart";

describe("Pivot → Chart conversion", () => {
  it("extracts cached categories and numeric series excluding totals", () => {
    const wb = newWorkbook("Sales");
    const sheet = wb.sheets[0]!;
    sheet.cells = {
      A1: { formula: null, value: { kind: "text", value: "Region" }, style: {} as never, comment: null },
      B1: { formula: null, value: { kind: "text", value: "Amount" }, style: {} as never, comment: null },
      A2: { formula: null, value: { kind: "text", value: "North" }, style: {} as never, comment: null },
      B2: { formula: null, value: { kind: "number", value: 100 }, style: {} as never, comment: null },
      A3: { formula: null, value: { kind: "text", value: "South" }, style: {} as never, comment: null },
      B3: { formula: null, value: { kind: "number", value: 250 }, style: {} as never, comment: null },
      A4: { formula: null, value: { kind: "text", value: "North" }, style: {} as never, comment: null },
      B4: { formula: null, value: { kind: "number", value: 50 }, style: {} as never, comment: null },
    };
    const pivot: PivotTable = {
      id: "p1",
      name: "Sales by Region",
      sourceSheet: sheet.name,
      source: "A1:B4",
      anchor: "D1",
      rows: ["Region"],
      columns: [],
      values: [{ field: "Amount", aggregation: "sum" }],
      filters: [],
      showRowTotals: true,
      showColumnTotals: true,
    };
    const placement = pivotToChartPlacement(pivot, wb, sheet, "column");
    expect(placement).not.toBeNull();
    expect(placement!.chart.title).toBe("Sales by Region");
    expect(placement!.chart.categoriesCache).toEqual(["North", "South"]);
    expect(placement!.chart.seriesValuesCache).toEqual([[150, 250]]);
    expect(placement!.chart.series).toHaveLength(1);
  });
});
