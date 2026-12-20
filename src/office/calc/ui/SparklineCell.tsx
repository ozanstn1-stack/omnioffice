export type SparklineKind = "line" | "column" | "winLoss";

export interface SparklineModel {
  location: string;
  range: string;
  kind: SparklineKind;
  color?: string | null;
  negativeColor?: string | null;
  showMarkers?: boolean;
}

/** Lightweight inline SVG sparkline renderer for Calc grid cells. */
export function SparklineCell({
  values,
  kind = "line",
  color = "#2563EB",
  negativeColor = "#DC2626",
  showMarkers = false,
  width = 88,
  height = 20,
}: {
  values: readonly number[];
  kind?: SparklineKind;
  color?: string | null;
  negativeColor?: string | null;
  showMarkers?: boolean;
  width?: number;
  height?: number;
}) {
  const nums = values.filter((n) => Number.isFinite(n));
  if (nums.length === 0) return null;
  const stroke = color || "#2563EB";
  const neg = negativeColor || "#DC2626";
  const pad = 2;
  const innerW = Math.max(4, width - pad * 2);
  const innerH = Math.max(4, height - pad * 2);

  if (kind === "column" || kind === "winLoss") {
    const min = kind === "winLoss" ? -1 : Math.min(0, ...nums);
    const max = kind === "winLoss" ? 1 : Math.max(0, ...nums);
    const span = Math.max(1e-9, max - min);
    const zeroY = pad + innerH - ((0 - min) / span) * innerH;
    const step = innerW / nums.length;
    const barW = Math.max(1.5, step * 0.72);
    return (
      <svg
        width={width}
        height={height}
        viewBox={`0 0 ${width} ${height}`}
        aria-hidden="true"
        className="pointer-events-none block"
        data-sparkline-kind={kind}
      >
        <line x1={pad} y1={zeroY} x2={width - pad} y2={zeroY} stroke="rgba(100,116,139,0.4)" strokeWidth="0.6" />
        {nums.map((raw, idx) => {
          const val = kind === "winLoss" ? (raw > 0 ? 1 : raw < 0 ? -1 : 0) : raw;
          const y = pad + innerH - ((val - min) / span) * innerH;
          const rectY = Math.min(y, zeroY);
          const rectH = Math.max(val === 0 ? 0 : 1, Math.abs(zeroY - y));
          const x = pad + idx * step + (step - barW) / 2;
          return <rect key={idx} x={x} y={rectY} width={barW} height={rectH} fill={val < 0 ? neg : stroke} />;
        })}
      </svg>
    );
  }

  const min = Math.min(...nums);
  const max = Math.max(...nums);
  const span = Math.max(1e-9, max - min);
  const points = nums.map((val, idx) => {
    const x = nums.length === 1 ? pad + innerW / 2 : pad + (idx / (nums.length - 1)) * innerW;
    const y = pad + innerH - ((val - min) / span) * innerH;
    return { x, y, val };
  });
  const d = points.map((p, i) => `${i === 0 ? "M" : "L"}${p.x.toFixed(1)} ${p.y.toFixed(1)}`).join(" ");
  return (
    <svg
      width={width}
      height={height}
      viewBox={`0 0 ${width} ${height}`}
      aria-hidden="true"
      className="pointer-events-none block"
      data-sparkline-kind="line"
    >
      <path d={d} fill="none" stroke={stroke} strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round" />
      {showMarkers
        ? points.map((p, i) => <circle key={i} cx={p.x} cy={p.y} r="1.6" fill={p.val < 0 ? neg : stroke} />)
        : null}
    </svg>
  );
}
