import { describe, expect, it } from "vitest";
import { emptyCell, newSheet, newWorkbook } from "../../lib/office-types";
import { computeSheetValues } from "./cells";
import { isSafeRegexPattern } from "./functions/regex";

function evalSheet(formulas: Record<string, string>, inputs: Record<string, string | number> = {}) {
  const sheet = newSheet("S1");
  for (const [addr, val] of Object.entries(inputs)) {
    sheet.cells[addr] = {
      ...emptyCell(),
      value: typeof val === "number" ? { kind: "number", value: val } : { kind: "text", value: val },
    };
  }
  for (const [addr, formula] of Object.entries(formulas)) {
    sheet.cells[addr] = { ...emptyCell(), formula };
  }
  const workbook = { ...newWorkbook(), sheets: [sheet] };
  return computeSheetValues(workbook, sheet);
}

describe("Calc Excel 365 regex functions", () => {
  it("evaluates REGEXTEST with default and case-insensitive modes", () => {
    const values = evalSheet(
      {
        B1: '=REGEXTEST(A1, "INV-[0-9]+")',
        B2: '=REGEXTEST(A1, "inv-[0-9]+")',
        B3: '=REGEXTEST(A1, "inv-[0-9]+", 1)',
        B4: '=REGEXTEST(A1, "inv-[0-9]+", 2)',
      },
      { A1: "Invoice INV-2048 paid" },
    );
    expect(values.get("B1")).toBe(true);
    expect(values.get("B2")).toBe(false);
    expect(values.get("B3")).toBe(true);
    expect(String(values.get("B4"))).toBe("#VALUE!");
  });

  it("evaluates REGEXEXTRACT modes 0, 1 (all matches spill), and 2 (capture groups spill)", () => {
    const values = evalSheet(
      {
        B1: '=REGEXEXTRACT(A1, "[A-Z]+-[0-9]+")',
        B2: '=REGEXEXTRACT(A1, "missing")',
        C1: '=REGEXEXTRACT(A1, "[A-Z]+-[0-9]+", 1)',
        C3: '=REGEXEXTRACT(A1, "([a-z]+)-([0-9]+)", 2, 1)',
      },
      { A1: "Items AA-10 and BB-20 ready" },
    );
    expect(values.get("B1")).toBe("AA-10");
    expect(String(values.get("B2"))).toBe("#N/A");
    expect(values.get("C1")).toBe("AA-10");
    expect(values.get("D1")).toBe("BB-20");
    expect(values.get("C3")).toBe("AA");
    expect(values.get("D3")).toBe("10");
  });

  it("evaluates REGEXREPLACE with all, positive, negative occurrences and backreferences", () => {
    const values = evalSheet(
      {
        B1: '=REGEXREPLACE(A1, "[0-9]+", "X")',
        B2: '=REGEXREPLACE(A1, "[0-9]+", "X", 2)',
        B3: '=REGEXREPLACE(A1, "[0-9]+", "X", -1)',
        B4: '=REGEXREPLACE("ada-12", "([a-z]+)-([0-9]+)", "$2:$1")',
        B5: '=REGEXREPLACE("abc", "([a-z])", "$1", 9)',
      },
      { A1: "a1 b22 c333" },
    );
    expect(values.get("B1")).toBe("aX bX cX");
    expect(values.get("B2")).toBe("a1 bX c333");
    expect(values.get("B3")).toBe("a1 b22 cX");
    expect(values.get("B4")).toBe("12:ada");
    expect(values.get("B5")).toBe("abc");
  });

  it("guards against ReDoS nested quantifiers and excessive pattern length", () => {
    expect(isSafeRegexPattern("(a+)+")).toBe(false);
    expect(isSafeRegexPattern("(a*)*")).toBe(false);
    expect(isSafeRegexPattern("(?:[0-9]+){2,}")).toBe(false);
    expect(isSafeRegexPattern(`(${"a".repeat(515)})`)).toBe(false);
    expect(isSafeRegexPattern("(\\d{4})-(\\d{2})-(\\d+)")).toBe(true);
    expect(isSafeRegexPattern("[a+]+")).toBe(true);

    const values = evalSheet({
      B1: '=REGEXTEST("aaaaaaaaaa!", "(a+)+$")',
      B2: '=REGEXEXTRACT("abc", "[invalid")',
      B3: `=REGEXTEST("x", "${"a".repeat(513)}")`,
    });
    expect(String(values.get("B1"))).toBe("#VALUE!");
    expect(String(values.get("B2"))).toBe("#VALUE!");
    expect(String(values.get("B3"))).toBe("#VALUE!");
  });
});
