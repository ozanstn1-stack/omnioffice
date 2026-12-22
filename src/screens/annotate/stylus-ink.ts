/**
 * Stylus / S-Pen pressure-sensitive ink & palm rejection utilities.
 * Keeps drawing responsive on Android tablets while gracefully degrading for
 * plain mouse/touch input without hardware pressure reporting.
 */

export interface InkSample {
  x: number;
  y: number;
  pressure: number;
}

/** Rejects finger/palm contact when stylus palm rejection is active. */
export function shouldRejectInkPointer(pointerType: string, palmRejection: boolean, hasSeenPen = false): boolean {
  if (!palmRejection) return false;
  if (pointerType === "pen") return false;
  if (pointerType === "touch") return true;
  if (pointerType === "mouse") return hasSeenPen && false;
  return false;
}

/** Maps normalized pointer pressure (0..1) to stroke width around `baseWidth`. */
export function strokeWidthFromPressure(baseWidth: number, pressure: number): number {
  const safeBase = Number.isFinite(baseWidth) && baseWidth > 0 ? baseWidth : 2;
  const clamped = Number.isFinite(pressure) ? Math.max(0.05, Math.min(1, pressure)) : 0.5;
  // Center default 0.5 pressure near 1.0x baseWidth; range ~0.46x..1.6x.
  const factor = 0.4 + clamped * 1.2;
  return Math.max(0.75, safeBase * factor);
}

/** Smooths jitter in raw stylus samples using a 3-point moving average. */
export function smoothInkSamples(samples: readonly InkSample[]): InkSample[] {
  if (samples.length <= 2) return samples.map((s) => ({ ...s }));
  const out: InkSample[] = [{ ...samples[0]! }];
  for (let i = 1; i < samples.length - 1; i += 1) {
    const prev = samples[i - 1]!;
    const curr = samples[i]!;
    const next = samples[i + 1]!;
    out.push({
      x: (prev.x + curr.x * 2 + next.x) / 4,
      y: (prev.y + curr.y * 2 + next.y) / 4,
      pressure: (prev.pressure + curr.pressure * 2 + next.pressure) / 4,
    });
  }
  out.push({ ...samples[samples.length - 1]! });
  return out;
}

/** Computes a single representative width when persisting to fixed-width PDF ink annotations. */
export function effectiveInkWidth(baseWidth: number, samples: readonly InkSample[]): number {
  if (samples.length === 0) return baseWidth;
  const avgPressure =
    samples.reduce((sum, s) => sum + (Number.isFinite(s.pressure) ? s.pressure : 0.5), 0) / samples.length;
  return Number(strokeWidthFromPressure(baseWidth, avgPressure).toFixed(2));
}

/**
 * Builds an SVG filled ribbon polygon path representing a variable-width
 * pressure-sensitive ink stroke.
 */
export function buildVariableWidthSvgPath(samples: readonly InkSample[], baseWidth: number): string {
  if (samples.length === 0) return "";
  if (samples.length === 1) {
    const pt = samples[0]!;
    const r = strokeWidthFromPressure(baseWidth, pt.pressure) / 2;
    return `M ${pt.x - r} ${pt.y} a ${r} ${r} 0 1 0 ${r * 2} 0 a ${r} ${r} 0 1 0 ${-r * 2} 0`;
  }
  const left: string[] = [];
  const right: string[] = [];
  for (let i = 0; i < samples.length; i += 1) {
    const prev = samples[Math.max(0, i - 1)]!;
    const curr = samples[i]!;
    const next = samples[Math.min(samples.length - 1, i + 1)]!;
    let dx = next.x - prev.x;
    let dy = next.y - prev.y;
    const len = Math.hypot(dx, dy) || 1;
    dx /= len;
    dy /= len;
    const nx = -dy;
    const ny = dx;
    const half = strokeWidthFromPressure(baseWidth, curr.pressure) / 2;
    left.push(`${(curr.x + nx * half).toFixed(2)} ${(curr.y + ny * half).toFixed(2)}`);
    right.push(`${(curr.x - nx * half).toFixed(2)} ${(curr.y - ny * half).toFixed(2)}`);
  }
  right.reverse();
  return `M ${left[0]} L ${left.slice(1).join(" L ")} L ${right.join(" L ")} Z`;
}
