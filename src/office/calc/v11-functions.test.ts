import { describe, expect, it } from "vitest";
import { evaluateFormula, functionCount } from "./formula";

const ctx = {
  getValue: () => "",
  sheetNames: ["Sheet1"],
  currentSheet: "Sheet1",
};

describe("Calc v11.0.0 functions", () => {
  it("reaches 301 registered functions", () => {
    expect(functionCount()).toBe(301);
  });

  it("evaluates VALUETOTEXT, BASE, DECIMAL", () => {
    expect(evaluateFormula('=VALUETOTEXT("Hi", 0)', ctx)).toBe("Hi");
    expect(evaluateFormula('=VALUETOTEXT("Hi", 1)', ctx)).toBe('"Hi"');
    expect(evaluateFormula("=VALUETOTEXT(TRUE)", ctx)).toBe("TRUE");
    expect(evaluateFormula("=BASE(255, 16, 4)", ctx)).toBe("00FF");
    expect(evaluateFormula("=BASE(7, 2)", ctx)).toBe("111");
    expect(evaluateFormula('=DECIMAL("FF", 16)', ctx)).toBe(255);
    expect(evaluateFormula('=DECIMAL("1010", 2)', ctx)).toBe(10);
    expect(String(evaluateFormula('=DECIMAL("G", 16)', ctx))).toBe("#NUM!");
  });

  it("evaluates BITAND, BITOR, BITXOR with >32-bit BigInt precision", () => {
    expect(evaluateFormula("=BITAND(13, 10)", ctx)).toBe(8);
    expect(evaluateFormula("=BITOR(13, 10)", ctx)).toBe(15);
    expect(evaluateFormula("=BITXOR(13, 10)", ctx)).toBe(7);
    expect(evaluateFormula("=BITAND(1099511627776, 1099511627777)", ctx)).toBe(1099511627776);
    expect(String(evaluateFormula("=BITAND(-1, 5)", ctx))).toBe("#NUM!");
  });

  it("evaluates PDURATION and RRI", () => {
    expect(Number(evaluateFormula("=PDURATION(0.025, 2000, 2200)", ctx))).toBeCloseTo(3.8599, 3);
    expect(Number(evaluateFormula("=RRI(8, 10000, 11100)", ctx))).toBeCloseTo(0.01313, 4);
    expect(String(evaluateFormula("=PDURATION(0, 100, 200)", ctx))).toBe("#NUM!");
    expect(String(evaluateFormula("=RRI(0, 100, 200)", ctx))).toBe("#NUM!");
  });
});
