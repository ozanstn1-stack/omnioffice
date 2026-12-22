/** Linear and exponential trendline fitting with coefficient of determination (R²). */

export type TrendlineKind = "none" | "linear" | "exponential";

export interface TrendlinePoint {
  x: number;
  y: number;
}

export interface TrendlineFit {
  kind: "linear" | "exponential";
  slope: number;
  intercept: number;
  r2: number;
  equation: string;
  evaluate: (x: number) => number;
  points: TrendlinePoint[];
}

function fmt(value: number): string {
  if (!Number.isFinite(value)) return "0";
  const abs = Math.abs(value);
  if (abs >= 1000 || (abs > 0 && abs < 0.01)) return value.toExponential(2);
  return value.toFixed(2);
}

/**
 * Fits a linear (`y = mx + b`) or exponential (`y = a * e^(bx)`) trendline to
 * `(x, y)` pairs. Returns `null` when fewer than 2 valid points exist or
 * variance on X is zero.
 */
export function fitTrendline(points: readonly TrendlinePoint[], kind: TrendlineKind): TrendlineFit | null {
  if (kind !== "linear" && kind !== "exponential") return null;
  const valid = points.filter((p) => Number.isFinite(p.x) && Number.isFinite(p.y) && (kind === "linear" || p.y > 0));
  if (valid.length < 2) return null;

  const n = valid.length;
  const ys = kind === "exponential" ? valid.map((p) => Math.log(p.y)) : valid.map((p) => p.y);
  const xs = valid.map((p) => p.x);

  const meanX = xs.reduce((acc, x) => acc + x, 0) / n;
  const meanY = ys.reduce((acc, y) => acc + y, 0) / n;
  let ssXX = 0;
  let ssXY = 0;
  let ssYY = 0;
  for (let i = 0; i < n; i += 1) {
    const dx = xs[i]! - meanX;
    const dy = ys[i]! - meanY;
    ssXX += dx * dx;
    ssXY += dx * dy;
    ssYY += dy * dy;
  }
  if (ssXX === 0) return null;

  const slope = ssXY / ssXX;
  const intercept = meanY - slope * meanX;
  const ssRes = ys.reduce((acc, y, i) => {
    const pred = slope * xs[i]! + intercept;
    return acc + (y - pred) * (y - pred);
  }, 0);
  const r2 = ssYY === 0 ? 1 : Math.max(0, Math.min(1, 1 - ssRes / ssYY));

  const minX = Math.min(...xs);
  const maxX = Math.max(...xs);
  if (kind === "linear") {
    const evaluate = (x: number) => slope * x + intercept;
    const sign = intercept >= 0 ? "+" : "-";
    return {
      kind,
      slope,
      intercept,
      r2,
      equation: `y = ${fmt(slope)}x ${sign} ${fmt(Math.abs(intercept))}`,
      evaluate,
      points: [
        { x: minX, y: evaluate(minX) },
        { x: maxX, y: evaluate(maxX) },
      ],
    };
  }

  const coeff = Math.exp(intercept);
  const evaluate = (x: number) => coeff * Math.exp(slope * x);
  const samples: TrendlinePoint[] = [];
  const segments = 16;
  for (let i = 0; i <= segments; i += 1) {
    const x = minX + ((maxX - minX) * i) / segments;
    samples.push({ x, y: evaluate(x) });
  }
  return {
    kind,
    slope,
    intercept: coeff,
    r2,
    equation: `y = ${fmt(coeff)}e^(${fmt(slope)}x)`,
    evaluate,
    points: samples,
  };
}
