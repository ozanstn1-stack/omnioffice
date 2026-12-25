import { describe, expect, it } from "vitest";
import { buildSolverReportSheet } from "./solver-report";

describe("Solver Answer & Sensitivity Report", () => {
  it("builds structured objective, variable, constraint, and sensitivity rows", () => {
    const sheet = buildSolverReportSheet(
      "Solver Report",
      {
        objectiveCell: "C1",
        goal: "max",
        targetValue: 0,
        variables: [
          { address: "A1", min: 0, max: 10 },
          { address: "B1", min: 0, max: 10 },
        ],
        constraints: [
          { cell: "D1", op: "<=", rhs: 10 },
          { cell: "E1", op: ">=", rhs: 2 },
        ],
      },
      {
        converged: true,
        objective: 42,
        values: { A1: 4, B1: 6 },
        iterations: 15,
        constraintsSatisfied: true,
        maxViolation: 0,
      },
      10,
      { A1: 1, B1: 1 },
      [
        { cell: "D1", op: "<=", rhs: 10, finalValue: 10 },
        { cell: "E1", op: ">=", rhs: 2, finalValue: 5 },
      ],
      { A1: 3, B1: 5 },
    );

    expect(sheet.name).toBe("Solver Report");
    const texts = Object.values(sheet.cells)
      .map((c) => (c.value.kind === "empty" ? "" : String(c.value.value)))
      .join(" | ");
    expect(texts).toContain("C1");
    expect(texts).toContain("42");
    expect(texts).toContain("Binding");
    expect(texts).toContain("Not Binding");
    expect(texts).toContain("A1");
    expect(texts).toContain("B1");
    expect(texts).toContain("3");
    expect(texts).toContain("5");
  });
});
