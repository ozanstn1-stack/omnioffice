import { describe, expect, it } from "vitest";
import "./functions";
import { evaluateFormula, functionCount } from "./formula";

const ctx = { currentSheet: "Sheet1", sheetNames: ["Sheet1"], getValue: () => "" };
function evalF(formula: string) {
  return evaluateFormula(formula, ctx);
}

describe("Calc v12.2.0 engineering functions", () => {
  it("registers 334 total functions", () => {
    expect(functionCount()).toBe(334);
  });

  it("converts binary, octal, and hex with two's complement", () => {
    expect(evalF('=BIN2DEC("1010")')).toBe(10);
    expect(evalF('=BIN2DEC("1111111111")')).toBe(-1);
    expect(evalF("=DEC2BIN(10, 8)")).toBe("00001010");
    expect(evalF("=OCT2DEC(17)")).toBe(15);
    expect(evalF("=DEC2OCT(15, 4)")).toBe("0017");
    expect(evalF('=HEX2DEC("FF")')).toBe(255);
    expect(evalF("=DEC2HEX(255, 4)")).toBe("00FF");
  });

  it("evaluates complex number operations", () => {
    expect(evalF("=COMPLEX(3, 4)")).toBe("3+4i");
    expect(evalF('=IMREAL("3+4i")')).toBe(3);
    expect(evalF('=IMAGINARY("3-4i")')).toBe(-4);
    expect(evalF('=IMABS("3+4i")')).toBe(5);
    expect(evalF('=IMSUM("1+2i", "3-5i")')).toBe("4-3i");
    expect(evalF('=IMSUB("5+4i", "2+1i")')).toBe("3+3i");
    expect(evalF('=IMPRODUCT("1+2i", "3+4i")')).toBe("-5+10i");
    expect(evalF('=IMDIV("1+2i", "1+2i")')).toBe("1");
  });

  it("converts units and evaluates DELTA/GESTEP", () => {
    expect(evalF('=CONVERT(1, "km", "m")')).toBe(1000);
    expect(evalF('=CONVERT(100, "C", "F")')).toBe(212);
    expect(evalF('=CONVERT(32, "F", "C")')).toBe(0);
    expect(evalF('=CONVERT(273.15, "K", "C")')).toBe(0);
    expect(evalF('=CONVERT(0, "C", "K")')).toBe(273.15);
    expect(evalF('=CONVERT(1, "kg", "lbm")')).toBeCloseTo(2.2046226, 5);
    expect(evalF('=CONVERT(1, "kg", "km")')).toMatchObject({ code: "#N/A" });
    expect(evalF('=CONVERT(1, "bogus", "m")')).toMatchObject({ code: "#N/A" });
    expect(evalF("=DELTA(5, 5)")).toBe(1);
    expect(evalF("=DELTA(5, 4)")).toBe(0);
    expect(evalF("=DELTA(0)")).toBe(1);
    expect(evalF("=GESTEP(5, 4)")).toBe(1);
    expect(evalF("=GESTEP(3, 4)")).toBe(0);
    expect(evalF("=GESTEP(-1)")).toBe(0);
  });

  it("handles negative bases, complex suffixes, and validation errors", () => {
    expect(evalF("=DEC2BIN(-1)")).toBe("1111111111");
    expect(evalF("=DEC2OCT(-1)")).toBe("7777777777");
    expect(evalF("=DEC2HEX(-1)")).toBe("FFFFFFFFFF");
    expect(evalF("=DEC2BIN(600)")).toMatchObject({ code: "#NUM!" });
    expect(evalF("=DEC2BIN(10, 1)")).toMatchObject({ code: "#NUM!" });
    expect(evalF('=BIN2DEC("abc")')).toMatchObject({ code: "#NUM!" });
    expect(evalF('=OCT2DEC("99")')).toMatchObject({ code: "#NUM!" });
    expect(evalF('=HEX2DEC("ZZ")')).toMatchObject({ code: "#NUM!" });
    expect(evalF('=COMPLEX(1, 2, "j")')).toBe("1+2j");
    expect(evalF('=COMPLEX(1, 2, "k")')).toMatchObject({ code: "#VALUE!" });
    expect(evalF("=COMPLEX(0, 1)")).toBe("i");
    expect(evalF("=COMPLEX(0, -1)")).toBe("-i");
    expect(evalF('=IMREAL("i")')).toBe(0);
    expect(evalF('=IMAGINARY("-i")')).toBe(-1);
    expect(evalF('=IMREAL("5")')).toBe(5);
    expect(evalF('=IMREAL("bad")')).toMatchObject({ code: "#NUM!" });
    expect(evalF('=IMREAL("")')).toMatchObject({ code: "#NUM!" });
    expect(evalF('=IMDIV("1+2i", "0")')).toMatchObject({ code: "#NUM!" });
  });
});
