import { describe, expect, it } from "vitest";
import { evaluateFormula, evaluateFormulaResult, evaluateToMatrix, functionCount, suggestFunctions } from "./formula";

const ctx = {
  getValue: (_sheet: string | null, address: string) => {
    const map: Record<string, number> = { A1: 1, A2: 2, A3: 3, A4: 4, B1: 10, B2: 20, B3: 30, B4: 40 };
    return map[address] ?? "";
  },
  sheetNames: ["Sheet1"],
  currentSheet: "Sheet1",
};

describe("Excel 365 LAMBDA family", () => {
  it("registers all lambda and grouping family functions in the catalogue (293 total)", () => {
    expect(functionCount()).toBe(293);
    for (const name of ["LAMBDA", "ISOMITTED", "MAP", "REDUCE", "SCAN", "BYROW", "BYCOL", "MAKEARRAY"]) {
      expect(suggestFunctions(name, 20)).toContain(name);
    }
  });

  it("evaluates direct LAMBDA calls, closures, optional args, and recursion", () => {
    expect(evaluateFormula("=LAMBDA(x, y, x + y)(3, 4)", ctx)).toBe(7);
    expect(evaluateFormula("=LAMBDA(x, y, IF(ISOMITTED(y), x * 10, x + y))(5)", ctx)).toBe(50);
    expect(evaluateFormula("=LAMBDA(x, y, IF(ISOMITTED(y), x * 10, x + y))(5, 2)", ctx)).toBe(7);
    expect(evaluateFormula("=LET(k, 3, f, LAMBDA(x, x * k), f(7))", ctx)).toBe(21);
    expect(evaluateFormula("=LET(fact, LAMBDA(n, IF(n<=1, 1, n*fact(n-1))), fact(5))", ctx)).toBe(120);
    // Bare lambda escapes as #CALC!
    expect(String(evaluateFormula("=LAMBDA(x, x+1)", ctx))).toBe("#CALC!");
    // Excessive recursion stops safely with #NUM!
    expect(String(evaluateFormula("=LET(loop, LAMBDA(n, loop(n+1)), loop(0))", ctx))).toBe("#NUM!");
  });

  it("evaluates MAP, REDUCE, SCAN, BYROW, BYCOL, and MAKEARRAY", () => {
    expect(evaluateToMatrix("=MAP(A1:A3, LAMBDA(x, x*2))", ctx)).toEqual([[2], [4], [6]]);
    expect(evaluateToMatrix("=MAP(A1:A3, B1:B3, LAMBDA(a, b, a+b))", ctx)).toEqual([[11], [22], [33]]);
    expect(evaluateFormula("=REDUCE(0, A1:A4, LAMBDA(acc, v, acc + v))", ctx)).toBe(10);
    expect(evaluateFormula("=REDUCE(A1:A4, LAMBDA(acc, v, acc * v))", ctx)).toBe(24);
    expect(evaluateToMatrix("=SCAN(0, A1:A4, LAMBDA(acc, v, acc + v))", ctx)).toEqual([[1], [3], [6], [10]]);
    expect(evaluateToMatrix("=BYROW({1,2;3,4}, LAMBDA(r, SUM(r)))", ctx)).toEqual([[3], [7]]);
    expect(evaluateToMatrix("=BYCOL({1,2;3,4}, LAMBDA(c, SUM(c)))", ctx)).toEqual([[4, 6]]);
    expect(evaluateToMatrix("=MAKEARRAY(2, 3, LAMBDA(r, c, r*10+c))", ctx)).toEqual([
      [11, 12, 13],
      [21, 22, 23],
    ]);
    // Non-scalar return from BYROW fails cleanly with #CALC!
    expect(String(evaluateFormulaResult("=BYROW({1,2;3,4}, LAMBDA(r, r))", ctx))).toContain("#CALC!");
  });
});
