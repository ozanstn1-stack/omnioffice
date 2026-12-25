import { describe, expect, it } from "vitest";
import { runSolver } from "./solver";

describe("Calc multi-variable Solver", () => {
  it("minimizes a 2D quadratic function", () => {
    const res = runSolver({
      goal: "min",
      variables: [
        { address: "A1", initial: 5 },
        { address: "B1", initial: -4 },
      ],
      evaluateObjective: ([x, y]) => (x! - 2) ** 2 + (y! + 3) ** 2,
    });
    expect(res.converged).toBe(true);
    expect(res.values.A1).toBeCloseTo(2, 3);
    expect(res.values.B1).toBeCloseTo(-3, 3);
    expect(res.objective).toBeCloseTo(0, 4);
  });

  it("maximizes under inequality constraint and bounds", () => {
    const res = runSolver({
      goal: "max",
      variables: [
        { address: "A1", initial: 0, min: 0, max: 10 },
        { address: "B1", initial: 0, min: 0, max: 10 },
      ],
      evaluateObjective: ([x, y]) => 3 * x! + 2 * y!,
      constraints: [{ op: "<=", rhs: 6, evaluate: ([x, y]) => x! + y! }],
    });
    expect(res.constraintsSatisfied).toBe(true);
    expect(res.values.A1! + res.values.B1!).toBeLessThanOrEqual(6.01);
    expect(res.objective).toBeGreaterThan(17.9);
  });

  it("solves target value goal", () => {
    const res = runSolver({
      goal: "value",
      targetValue: 25,
      variables: [{ address: "A1", initial: 1, min: 0, max: 20 }],
      evaluateObjective: ([x]) => x! * x!,
    });
    expect(res.converged).toBe(true);
    expect(res.values.A1).toBeCloseTo(5, 2);
  });
});
