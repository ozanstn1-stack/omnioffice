import { describe, expect, it } from "vitest";
import { defaultCellStyle, newSheet, newWorkbook, type Cell } from "../../lib/office-types";
import { consolidateRanges } from "./consolidate";

function numCell(v: number): Cell {
  return { value: { kind: "number", value: v }, formula: null, style: defaultCellStyle(), comment: null };
}
function textCell(v: string): Cell {
  return { value: { kind: "text", value: v }, formula: null, style: defaultCellStyle(), comment: null };
}

describe("Data Consolidate engine", () => {
  it("consolidates ranges by position across multiple sheets", () => {
    const wb = newWorkbook("Consolidate");
    const s1 = newSheet("Q1");
    s1.cells = { A1: numCell(10), B1: numCell(20), A2: numCell(30), B2: numCell(40) };
    const s2 = newSheet("Q2");
    s2.cells = { A1: numCell(5), B1: numCell(15), A2: numCell(25), B2: numCell(35) };
    wb.sheets = [s1, s2];

    const sum = consolidateRanges(wb, {
      op: "sum",
      mode: "position",
      sources: [
        { sheetName: "Q1", range: "A1:B2" },
        { sheetName: "Q2", range: "A1:B2" },
      ],
    });
    expect(sum.sourceCount).toBe(2);
    expect(sum.matrix).toEqual([
      [15, 35],
      [55, 75],
    ]);

    const avg = consolidateRanges(wb, {
      op: "average",
      mode: "position",
      sources: [
        { sheetName: "Q1", range: "A1:B2" },
        { sheetName: "Q2", range: "A1:B2" },
      ],
    });
    expect(avg.matrix).toEqual([
      [7.5, 17.5],
      [27.5, 37.5],
    ]);
  });

  it("consolidates ranges by row and column labels", () => {
    const wb = newWorkbook("Labels");
    const s1 = newSheet("North");
    s1.cells = {
      A1: textCell("Item"),
      B1: textCell("Sales"),
      A2: textCell("Apples"),
      B2: numCell(100),
      A3: textCell("Pears"),
      B3: numCell(50),
    };
    const s2 = newSheet("South");
    s2.cells = {
      A1: textCell("Item"),
      B1: textCell("Sales"),
      A2: textCell("Pears"),
      B2: numCell(30),
      A3: textCell("Oranges"),
      B3: numCell(20),
    };
    wb.sheets = [s1, s2];

    const res = consolidateRanges(wb, {
      op: "sum",
      mode: "byLabels",
      sources: [
        { sheetName: "North", range: "A1:B3" },
        { sheetName: "South", range: "A1:B3" },
      ],
    });
    expect(res.matrix).toEqual([
      ["", "Sales"],
      ["Apples", 100],
      ["Pears", 80],
      ["Oranges", 20],
    ]);

    const max = consolidateRanges(wb, {
      op: "max",
      mode: "byLabels",
      sources: [
        { sheetName: "North", range: "A1:B3" },
        { sheetName: "South", range: "A1:B3" },
      ],
    });
    expect(max.matrix[2]).toEqual(["Pears", 50]);
  });
});
