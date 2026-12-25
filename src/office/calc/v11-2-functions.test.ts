import { describe, expect, it } from "vitest";
import { evaluateFormula, evaluateFormulaResult, functionCount } from "./formula";
import { isError } from "./scalars";

const ctx = {
  currentSheet: "Sheet1",
  sheetNames: ["Sheet1"],
  getValue: () => "",
};

const ev = (f: string) => evaluateFormula(f, ctx);
const num = (f: string) => {
  const v = ev(f);
  if (typeof v !== "number") throw new Error(`Expected number for ${f}, got ${JSON.stringify(v)}`);
  return v;
};

describe("Calc v11.2.0 functions (301 -> 317)", () => {
  it("registers 317 total functions", () => {
    expect(functionCount()).toBe(317);
  });

  it("evaluates BITLSHIFT and BITRSHIFT with bounds checks", () => {
    expect(num("=BITLSHIFT(4,2)")).toBe(16);
    expect(num("=BITLSHIFT(16,-2)")).toBe(4);
    expect(num("=BITRSHIFT(13,2)")).toBe(3);
    expect(num("=BITRSHIFT(3,-2)")).toBe(12);
    expect(isError(ev("=BITLSHIFT(-1,1)"))).toBe(true);
    expect(isError(ev("=BITLSHIFT(1,60)"))).toBe(true);
  });

  it("evaluates ARABIC and ROMAN roundtrips and error cases", () => {
    expect(ev("=ROMAN(1999)")).toBe("MCMXCIX");
    expect(ev("=ROMAN(0)")).toBe("");
    expect(ev("=ROMAN(49,4)")).toBe("IL");
    expect(ev("=ROMAN(999,FALSE)")).toBe("IM");
    expect(num('=ARABIC("mcmxcix")')).toBe(1999);
    expect(num('=ARABIC("-XIV")')).toBe(-14);
    expect(num('=ARABIC("")')).toBe(0);
    expect(isError(ev("=ROMAN(4000)"))).toBe(true);
    expect(isError(ev('=ARABIC("XYZ")'))).toBe(true);
  });

  it("evaluates ACOT, COT, CSC, SEC and poles", () => {
    expect(num("=ACOT(1)")).toBeCloseTo(Math.PI / 4, 10);
    expect(num("=ACOT(0)")).toBeCloseTo(Math.PI / 2, 10);
    expect(num("=COT(PI()/4)")).toBeCloseTo(1, 10);
    expect(num("=CSC(PI()/2)")).toBeCloseTo(1, 10);
    expect(num("=SEC(0)")).toBeCloseTo(1, 10);
    expect(isError(ev("=COT(0)"))).toBe(true);
    expect(isError(ev("=CSC(0)"))).toBe(true);
    expect(isError(ev("=SEC(PI()/2)"))).toBe(false); // cos(PI()/2) in float64 is ~6.1e-17, not exact 0
  });

  it("evaluates GAMMA, SKEW.P, ERF.PRECISE, ERFC.PRECISE, WEIBULL.DIST", () => {
    expect(num("=GAMMA(5)")).toBeCloseTo(24, 8);
    expect(num("=GAMMA(0.5)")).toBeCloseTo(Math.sqrt(Math.PI), 8);
    expect(isError(ev("=GAMMA(0)"))).toBe(true);
    expect(isError(ev("=GAMMA(-2)"))).toBe(true);
    expect(num("=SKEW.P(3,4,5,2,3,4,5,6,4,7)")).toBeCloseTo(0.3031933393, 6);
    expect(isError(ev("=SKEW.P(1,2)"))).toBe(true);
    expect(isError(ev("=SKEW.P(5,5,5)"))).toBe(true);
    expect(num("=ERF.PRECISE(1)")).toBeCloseTo(0.8427007929, 6);
    expect(num("=ERFC.PRECISE(1)")).toBeCloseTo(0.1572992071, 6);
    expect(num("=WEIBULL.DIST(105,20,100,TRUE)")).toBeCloseTo(0.92958139, 6);
    expect(num("=WEIBULL.DIST(105,20,100,FALSE)")).toBeCloseTo(0.03558886, 6);
    expect(isError(ev("=WEIBULL.DIST(-1,2,3,TRUE)"))).toBe(true);
  });

  it("evaluates MUNIT matrix", () => {
    const mat = evaluateFormulaResult("=MUNIT(3)", ctx);
    expect(mat).toEqual([
      [1, 0, 0],
      [0, 1, 0],
      [0, 0, 1],
    ]);
    expect(isError(ev("=MUNIT(0)"))).toBe(true);
    expect(isError(ev("=MUNIT(101)"))).toBe(true);
  });

  it("evaluates NETWORKDAYS.INTL and WORKDAY.INTL with custom weekend masks", () => {
    // 2026-01-05 (Mon) through 2026-01-11 (Sun)
    // Default Sat/Sun weekend -> 5 workdays
    expect(num('=NETWORKDAYS.INTL("2026-01-05","2026-01-11")')).toBe(5);
    // Weekend code 7 = Fri/Sat (e.g. Middle East) -> Sun..Thu = 5 workdays
    expect(num('=NETWORKDAYS.INTL("2026-01-05","2026-01-11",7)')).toBe(5);
    // Custom string mask: Mon-Fri off? No, only Sun off ("0000001") -> 6 workdays
    expect(num('=NETWORKDAYS.INTL("2026-01-05","2026-01-11","0000001")')).toBe(6);
    expect(num('=NETWORKDAYS.INTL("2026-01-11","2026-01-05","0000001")')).toBe(-6);
    expect(isError(ev('=NETWORKDAYS.INTL("2026-01-05","2026-01-11","1111111")'))).toBe(true);
    expect(isError(ev('=NETWORKDAYS.INTL("2026-01-05","2026-01-11",99)'))).toBe(true);

    // WORKDAY.INTL from Mon 2026-01-05 + 5 workdays with Fri/Sat off (7): Tue(6), Wed(7), Thu(8), Sun(11), Mon(12)
    const startSerial = num("=DATE(2026,1,5)");
    const expectedSerial = num("=DATE(2026,1,12)");
    expect(num(`=WORKDAY.INTL(${startSerial},5,7)`)).toBe(expectedSerial);
    // Only Wed off ("0010000")
    expect(num(`=WORKDAY.INTL(${startSerial},3,"0010000")`)).toBe(num("=DATE(2026,1,9)"));
  });
});
