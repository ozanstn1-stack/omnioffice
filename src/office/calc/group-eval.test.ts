import { describe, expect, it } from "vitest";
import { evaluateFormula, evaluateToMatrix, type FormulaContext } from "./formula";

function makeCtx(grid: Record<string, string | number | boolean>): FormulaContext {
  return {
    getValue: (_sheet: string | null, address: string) => grid[address.toUpperCase()] ?? "",
    sheetNames: ["Sheet1"],
    currentSheet: "Sheet1",
  };
}

const SALES_GRID: Record<string, string | number> = {
  A1: "Region",
  B1: "Quarter",
  C1: "Amount",
  A2: "North",
  B2: "Q1",
  C2: 100,
  A3: "North",
  B3: "Q2",
  C3: 150,
  A4: "South",
  B4: "Q1",
  C4: 250,
};

describe("Calc 10.0 array-grouping functions", () => {
  it("computes PERCENTOF subset over total", () => {
    const out = evaluateFormula("=PERCENTOF(C2:C3, C2:C4)", makeCtx(SALES_GRID));
    expect(out).toBeCloseTo(0.5, 6);
    expect(String(evaluateFormula("=PERCENTOF(C2:C2, D1:D2)", makeCtx(SALES_GRID)))).toBe("#DIV/0!");
  });

  it("trims empty leading and trailing rows and columns with TRIMRANGE", () => {
    const grid = {
      A1: "",
      B1: "",
      C1: "",
      A2: "",
      B2: 10,
      C2: 20,
      A3: "",
      B3: 30,
      C3: 40,
      A4: "",
      B4: "",
      C4: "",
    };
    expect(evaluateToMatrix("=TRIMRANGE(A1:C4)", makeCtx(grid))).toEqual([
      [10, 20],
      [30, 40],
    ]);
    expect(evaluateToMatrix("=TRIMRANGE(A1:C4, 1, 0)", makeCtx(grid))).toEqual([
      ["", 10, 20],
      ["", 30, 40],
      ["", "", ""],
    ]);
  });

  it("groups and sums with GROUPBY including headers and grand total", () => {
    const out = evaluateToMatrix("=GROUPBY(A1:A4, C1:C4, SUM, 3, 1, 1)", makeCtx(SALES_GRID));
    expect(out).toEqual([
      ["Region", "Amount"],
      ["North", 250],
      ["South", 250],
      ["Total", 500],
    ]);
  });

  it("supports GROUPBY with PERCENTOF and LAMBDA aggregators", () => {
    const pct = evaluateToMatrix("=GROUPBY(A2:A4, C2:C4, PERCENTOF, 0, 0, 1)", makeCtx(SALES_GRID));
    expect(pct).toEqual([
      ["North", 0.5],
      ["South", 0.5],
    ]);
    const custom = evaluateToMatrix("=GROUPBY(A2:A4, C2:C4, LAMBDA(v, SUM(v)*2), 0, 0, 1)", makeCtx(SALES_GRID));
    expect(custom).toEqual([
      ["North", 500],
      ["South", 500],
    ]);
  });

  it("pivots rows and columns with PIVOTBY", () => {
    const out = evaluateToMatrix("=PIVOTBY(A1:A4, B1:B4, C1:C4, SUM, 3, 1, 1, 1, 1)", makeCtx(SALES_GRID));
    expect(out).toEqual([
      ["Region", "Q1", "Q2", "Total"],
      ["North", 100, 150, 250],
      ["South", 250, "", 250],
      ["Total", 350, 150, 500],
    ]);
  });
});
