import { describe, expect, it } from "vitest";
import { fitTrendline } from "./trendline";

describe("Calc 10.0 trendline fitting", () => {
  it("fits a linear trendline with exact R² = 1", () => {
    const fit = fitTrendline(
      [
        { x: 1, y: 3 },
        { x: 2, y: 5 },
        { x: 3, y: 7 },
        { x: 4, y: 9 },
      ],
      "linear",
    );
    expect(fit).not.toBeNull();
    expect(fit!.slope).toBeCloseTo(2, 6);
    expect(fit!.intercept).toBeCloseTo(1, 6);
    expect(fit!.r2).toBeCloseTo(1, 6);
    expect(fit!.equation).toContain("y =");
  });

  it("fits an exponential trendline and rejects invalid inputs", () => {
    const fit = fitTrendline(
      [
        { x: 0, y: 2 },
        { x: 1, y: 2 * Math.exp(0.5) },
        { x: 2, y: 2 * Math.exp(1.0) },
      ],
      "exponential",
    );
    expect(fit).not.toBeNull();
    expect(fit!.intercept).toBeCloseTo(2, 5);
    expect(fit!.slope).toBeCloseTo(0.5, 5);
    expect(fit!.r2).toBeCloseTo(1, 5);
    expect(fit!.points.length).toBeGreaterThan(2);

    expect(fitTrendline([{ x: 1, y: 2 }], "linear")).toBeNull();
    expect(
      fitTrendline(
        [
          { x: 1, y: -2 },
          { x: 2, y: 4 },
        ],
        "exponential",
      ),
    ).toBeNull();
    expect(
      fitTrendline(
        [
          { x: 1, y: 2 },
          { x: 2, y: 4 },
        ],
        "none",
      ),
    ).toBeNull();
  });
});
