/** Pure geometry helpers for the offline PDF Reader calibrated measure ruler (72 pt = 25.4 mm). */

export type MeasureUnit = "mm" | "cm" | "m" | "in" | "pt";

export interface MeasurePoint {
  x: number;
  y: number;
}

export const SCALE_PRESETS: ReadonlyArray<{ label: string; ratio: number }> = [
  { label: "1:1", ratio: 1 },
  { label: "1:20", ratio: 20 },
  { label: "1:50", ratio: 50 },
  { label: "1:100", ratio: 100 },
  { label: "1:200", ratio: 200 },
];

export const PT_PER_INCH = 72;
export const MM_PER_INCH = 25.4;

export function distancePt(a: MeasurePoint, b: MeasurePoint): number {
  return Math.hypot(b.x - a.x, b.y - a.y);
}

export function polylineLengthPt(points: ReadonlyArray<MeasurePoint>): number {
  let total = 0;
  for (let i = 1; i < points.length; i++) {
    total += distancePt(points[i - 1]!, points[i]!);
  }
  return total;
}

/** Shoelace formula returning non-negative area in pt². */
export function polygonAreaPt2(points: ReadonlyArray<MeasurePoint>): number {
  if (points.length < 3) return 0;
  let sum = 0;
  for (let i = 0; i < points.length; i++) {
    const a = points[i]!;
    const b = points[(i + 1) % points.length]!;
    sum += a.x * b.y - b.x * a.y;
  }
  return Math.abs(sum) / 2;
}

function unitFactorFromPt(unit: MeasureUnit): number {
  if (unit === "pt") return 1;
  if (unit === "in") return 1 / PT_PER_INCH;
  const mmPerPt = MM_PER_INCH / PT_PER_INCH;
  if (unit === "mm") return mmPerPt;
  if (unit === "cm") return mmPerPt / 10;
  return mmPerPt / 1000;
}

export function formatMeasurement(ptValue: number, isArea: boolean, scaleRatio: number, unit: MeasureUnit): string {
  const safeScale = Number.isFinite(scaleRatio) && scaleRatio > 0 ? scaleRatio : 1;
  const factor = unitFactorFromPt(unit) * safeScale;
  const scaled = isArea ? ptValue * factor * factor : ptValue * factor;
  const decimals = unit === "m" ? 3 : unit === "cm" || unit === "in" ? 2 : 1;
  const formatted = Number.isFinite(scaled) ? scaled.toFixed(decimals) : "0";
  return isArea ? `${formatted} ${unit}²` : `${formatted} ${unit}`;
}
