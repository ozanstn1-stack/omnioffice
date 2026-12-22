import { describe, expect, it } from "vitest";
import {
  buildVariableWidthSvgPath,
  effectiveInkWidth,
  shouldRejectInkPointer,
  smoothInkSamples,
  strokeWidthFromPressure,
} from "./stylus-ink";

describe("Android stylus / S-Pen pressure ink helpers", () => {
  it("rejects touch pointers only when palm rejection is enabled", () => {
    expect(shouldRejectInkPointer("touch", false)).toBe(false);
    expect(shouldRejectInkPointer("touch", true)).toBe(true);
    expect(shouldRejectInkPointer("pen", true)).toBe(false);
    expect(shouldRejectInkPointer("mouse", true)).toBe(false);
  });

  it("maps pressure to stroke width and smooths jitter", () => {
    const light = strokeWidthFromPressure(4, 0.1);
    const heavy = strokeWidthFromPressure(4, 0.9);
    expect(heavy).toBeGreaterThan(light);
    expect(strokeWidthFromPressure(4, 0.5)).toBeCloseTo(4, 5);

    const smoothed = smoothInkSamples([
      { x: 0, y: 0, pressure: 0.2 },
      { x: 10, y: 20, pressure: 0.8 },
      { x: 20, y: 0, pressure: 0.2 },
    ]);
    expect(smoothed.length).toBe(3);
    expect(smoothed[1]!.y).toBe(10);
    expect(effectiveInkWidth(4, smoothed)).toBeGreaterThan(2);

    const path = buildVariableWidthSvgPath(smoothed, 4);
    expect(path.startsWith("M ")).toBe(true);
    expect(path.endsWith(" Z")).toBe(true);
  });
});
