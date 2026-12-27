import { describe, expect, it } from "vitest";
import { distancePt, formatMeasurement, polygonAreaPt2, polylineLengthPt, PT_PER_INCH } from "./measure-math";

describe("PDF Reader measure-math", () => {
  it("computes Euclidean distance, polyline length, and polygon area accurately", () => {
    expect(distancePt({ x: 0, y: 0 }, { x: 3, y: 4 })).toBe(5);
    expect(
      polylineLengthPt([
        { x: 0, y: 0 },
        { x: 10, y: 0 },
        { x: 10, y: 20 },
      ]),
    ).toBe(30);
    expect(
      polygonAreaPt2([
        { x: 0, y: 0 },
        { x: 10, y: 0 },
      ]),
    ).toBe(0);
    expect(
      polygonAreaPt2([
        { x: 0, y: 0 },
        { x: 100, y: 0 },
        { x: 100, y: 50 },
        { x: 0, y: 50 },
      ]),
    ).toBe(5000);
  });

  it("formats scaled measurements across mm, cm, m, in, and pt", () => {
    expect(formatMeasurement(PT_PER_INCH, false, 1, "in")).toBe("1.00 in");
    expect(formatMeasurement(PT_PER_INCH, false, 1, "mm")).toBe("25.4 mm");
    expect(formatMeasurement(PT_PER_INCH, false, 1, "cm")).toBe("2.54 cm");
    expect(formatMeasurement(PT_PER_INCH, false, 100, "m")).toBe("2.540 m");
    expect(formatMeasurement(72, false, 1, "pt")).toBe("72.0 pt");
    expect(formatMeasurement(PT_PER_INCH * PT_PER_INCH, true, 1, "in")).toBe("1.00 in²");
    expect(formatMeasurement(PT_PER_INCH, false, -5, "in")).toBe("1.00 in");
  });
});
