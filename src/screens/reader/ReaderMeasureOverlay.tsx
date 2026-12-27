import { useState } from "react";
import {
  formatMeasurement,
  polygonAreaPt2,
  polylineLengthPt,
  SCALE_PRESETS,
  type MeasurePoint,
  type MeasureUnit,
} from "./measure-math";

export interface ReaderMeasureOverlayProps {
  pageWidthPt: number;
  pageHeightPt: number;
  scale: number;
  onClose: () => void;
  t: (key: string) => string;
}

const UNITS: ReadonlyArray<MeasureUnit> = ["mm", "cm", "m", "in", "pt"];

export function ReaderMeasureOverlay({ pageWidthPt, pageHeightPt, scale, onClose, t }: ReaderMeasureOverlayProps) {
  const [points, setPoints] = useState<MeasurePoint[]>([]);
  const [unit, setUnit] = useState<MeasureUnit>("mm");
  const [scaleRatio, setScaleRatio] = useState<number>(1);
  const [mode, setMode] = useState<"distance" | "area">("distance");
  const [copied, setCopied] = useState(false);

  const rawValue = mode === "area" ? polygonAreaPt2(points) : polylineLengthPt(points);
  const formatted = formatMeasurement(rawValue, mode === "area", scaleRatio, unit);

  const handleSvgClick = (event: React.MouseEvent<SVGSVGElement>) => {
    const rect = event.currentTarget.getBoundingClientRect();
    if (!rect.width || !rect.height) return;
    const x = ((event.clientX - rect.left) / rect.width) * pageWidthPt;
    const y = ((event.clientY - rect.top) / rect.height) * pageHeightPt;
    setPoints((prev) => [...prev, { x, y }]);
    setCopied(false);
  };

  const handleCopy = async () => {
    try {
      await navigator.clipboard.writeText(formatted);
      setCopied(true);
    } catch {
      setCopied(false);
    }
  };

  const polyPoints = points.map((p) => `${p.x},${p.y}`).join(" ");

  return (
    <div
      style={{
        position: "absolute",
        inset: 0,
        zIndex: 20,
        pointerEvents: "none",
      }}
    >
      <div
        style={{
          position: "sticky",
          top: 8,
          margin: "0 auto",
          width: "fit-content",
          display: "flex",
          gap: 6,
          alignItems: "center",
          padding: "4px 8px",
          borderRadius: 8,
          background: "var(--surface, #1e1e24)",
          color: "var(--text, #f3f4f6)",
          border: "1px solid var(--border, #3f3f46)",
          pointerEvents: "auto",
          fontSize: 12,
        }}
      >
        <select
          aria-label={t("reader.measureMode")}
          value={mode}
          onChange={(e) => setMode(e.target.value as "distance" | "area")}
        >
          <option value="distance">{t("reader.measureDistance")}</option>
          <option value="area">{t("reader.measureArea")}</option>
        </select>
        <select
          aria-label={t("reader.measureScale")}
          value={scaleRatio}
          onChange={(e) => setScaleRatio(Number(e.target.value))}
        >
          {SCALE_PRESETS.map((preset) => (
            <option key={preset.label} value={preset.ratio}>
              {preset.label}
            </option>
          ))}
        </select>
        <select
          aria-label={t("reader.measureUnit")}
          value={unit}
          onChange={(e) => setUnit(e.target.value as MeasureUnit)}
        >
          {UNITS.map((u) => (
            <option key={u} value={u}>
              {u}
            </option>
          ))}
        </select>
        <strong data-testid="measure-readout">{formatted}</strong>
        <button type="button" onClick={handleCopy}>
          {copied ? t("reader.measureCopied") : t("reader.measureCopy")}
        </button>
        <button type="button" onClick={() => setPoints([])}>
          {t("reader.measureClear")}
        </button>
        <button type="button" onClick={onClose}>
          {t("reader.measureClose")}
        </button>
      </div>
      <svg
        width={pageWidthPt * scale}
        height={pageHeightPt * scale}
        viewBox={`0 0 ${pageWidthPt} ${pageHeightPt}`}
        onClick={handleSvgClick}
        style={{
          position: "absolute",
          inset: 0,
          cursor: "crosshair",
          pointerEvents: "auto",
        }}
      >
        {points.length >= 2 &&
          (mode === "area" && points.length >= 3 ? (
            <polygon points={polyPoints} fill="rgba(59,130,246,0.18)" stroke="#3b82f6" strokeWidth={1.5} />
          ) : (
            <polyline points={polyPoints} fill="none" stroke="#3b82f6" strokeWidth={1.5} />
          ))}
        {points.map((pt, idx) => (
          <circle key={`${idx}-${pt.x}-${pt.y}`} cx={pt.x} cy={pt.y} r={3.5} fill="#ef4444" />
        ))}
      </svg>
    </div>
  );
}
export default ReaderMeasureOverlay;
