import { describe, expect, it } from "vitest";
import { emptyCell, newSheet, newWorkbook, type Cell } from "../../lib/office-types";
import { computeDataTable1D, computeDataTable2D, evaluateScenarios } from "./what-if";

const num = (value: number): Cell => ({ ...emptyCell(), value: { kind: "number", value } });
const fx = (formula: string): Cell => ({ ...emptyCell(), formula });

function revenueWorkbook() {
  const sheet = newSheet("Model");
  sheet.cells = {
    A1: num(10), // price
    B1: num(5), // quantity
    C1: fx("=A1*B1"), // revenue
  };
  return { ...newWorkbook(), sheets: [sheet] };
}

describe("Calc 10.0 What-If analysis", () => {
  it("evaluates named scenarios without mutating the source workbook", () => {
    const wb = revenueWorkbook();
    const table = evaluateScenarios(
      wb,
      0,
      [
        {
          id: "base",
          name: "Base",
          changingCells: [{ address: "A1", value: 10 }],
        },
        {
          id: "bull",
          name: "Bull",
          changingCells: [
            { address: "A1", value: 20 },
            { address: "B1", value: 8 },
          ],
        },
      ],
      ["C1"],
    );
    expect(table.headers).toEqual(["Result Cell", "Base", "Bull"]);
    expect(table.rows).toEqual([["C1", 50, 160]]);
    // Original workbook remains unchanged.
    expect(wb.sheets[0]!.cells.A1?.value).toEqual({ kind: "number", value: 10 });
  });

  it("computes 1D and 2D data tables accurately", () => {
    const wb = revenueWorkbook();
    const t1 = computeDataTable1D(wb, 0, "C1", "A1", [10, 15, 20]);
    expect(t1.headers).toEqual(["A1", "C1"]);
    expect(t1.rows).toEqual([
      [10, 50],
      [15, 75],
      [20, 100],
    ]);

    const t2 = computeDataTable2D(wb, 0, "C1", "A1", [10, 20], "B1", [2, 4, 6]);
    expect(t2.headers).toEqual(["C1", "2", "4", "6"]);
    expect(t2.rows).toEqual([
      [10, 20, 40, 60],
      [20, 40, 80, 120],
    ]);
  });
});
