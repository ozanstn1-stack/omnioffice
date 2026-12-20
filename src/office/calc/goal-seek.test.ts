import { describe, expect, it } from "vitest";
import { solveGoalSeek } from "./goal-seek";

describe("solveGoalSeek", () => {
  it("solves linear equation accurately", () => {
    const res = solveGoalSeek({ initialValue: 0, targetValue: 100, evaluate: (x) => 2 * x + 10 });
    expect(res.converged).toBe(true);
    expect(res.value).toBeCloseTo(45, 5);
    expect(res.achieved).toBeCloseTo(100, 5);
  });

  it("solves nonlinear quadratic equation", () => {
    const res = solveGoalSeek({ initialValue: 1, targetValue: 25, evaluate: (x) => x * x });
    expect(res.converged).toBe(true);
    expect(res.value).toBeCloseTo(5, 5);
  });

  it("reports flat_derivative on constant formula", () => {
    const res = solveGoalSeek({ initialValue: 3, targetValue: 50, evaluate: () => 12 });
    expect(res.converged).toBe(false);
    expect(res.error).toBe("flat_derivative");
  });

  it("reports formula_error when evaluation yields NaN", () => {
    const res = solveGoalSeek({ initialValue: 0, targetValue: 10, evaluate: () => NaN });
    expect(res.converged).toBe(false);
    expect(res.error).toBe("formula_error");
  });
});
