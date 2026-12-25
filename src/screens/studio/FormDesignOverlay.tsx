import { useRef, useState } from "react";
import {
  displayRectToPageRect,
  displayedPageSize,
  pageRectToDisplayRect,
  type StudioPageGeometry,
} from "./StudioGeometry";

const GRID_PT = 8;

function snap(value: number, enabled: boolean): number {
  return enabled ? Math.round(value / GRID_PT) * GRID_PT : Math.round(value * 10) / 10;
}

function clampRect(
  rect: [number, number, number, number],
  geometry: StudioPageGeometry,
  minWidthPt: number,
  minHeightPt: number,
): [number, number, number, number] {
  const w = Math.max(minWidthPt, Math.min(geometry.width, rect[2] - rect[0]));
  const h = Math.max(minHeightPt, Math.min(geometry.height, rect[3] - rect[1]));
  const x0 = Math.max(0, Math.min(geometry.width - w, rect[0]));
  const y0 = Math.max(0, Math.min(geometry.height - h, rect[1]));
  return [
    Math.round(x0 * 10) / 10,
    Math.round(y0 * 10) / 10,
    Math.round((x0 + w) * 10) / 10,
    Math.round((y0 + h) * 10) / 10,
  ];
}

export interface FormDesignOverlayProps {
  geometry: StudioPageGeometry;
  rect: [number, number, number, number];
  onChange: (rect: [number, number, number, number]) => void;
  snapToGrid?: boolean;
  label?: string;
  tone?: "accent" | "ok";
  minWidthPt?: number;
  minHeightPt?: number;
}

export function FormDesignOverlay({
  geometry,
  rect,
  onChange,
  snapToGrid = true,
  label,
  tone = "accent",
  minWidthPt = 16,
  minHeightPt = 14,
}: FormDesignOverlayProps) {
  const rootRef = useRef<HTMLDivElement | null>(null);
  const dragRef = useRef<{
    mode: "move" | "resize";
    startX: number;
    startY: number;
    startRect: [number, number, number, number];
  } | null>(null);
  const [dragging, setDragging] = useState(false);

  const displayed = displayedPageSize(geometry);
  const display = pageRectToDisplayRect(rect, geometry);
  const widthPt = Math.max(0, rect[2] - rect[0]);
  const heightPt = Math.max(0, rect[3] - rect[1]);
  const stroke = tone === "ok" ? "var(--ok, #16a34a)" : "var(--accent)";

  const scale = (): { widthPx: number; heightPx: number } | null => {
    const bounds = rootRef.current?.getBoundingClientRect();
    if (!bounds || bounds.width < 1 || bounds.height < 1) return null;
    return { widthPx: bounds.width, heightPx: bounds.height };
  };

  const startDrag = (event: React.PointerEvent, mode: "move" | "resize") => {
    event.stopPropagation();
    dragRef.current = { mode, startX: event.clientX, startY: event.clientY, startRect: rect };
    setDragging(true);
    (event.currentTarget as HTMLElement).setPointerCapture?.(event.pointerId);
  };

  const handleMove = (event: React.PointerEvent) => {
    const drag = dragRef.current;
    if (!drag) return;
    const s = scale();
    if (!s) return;
    const startDisplay = pageRectToDisplayRect(drag.startRect, geometry);
    const dxNorm = (event.clientX - drag.startX) / s.widthPx;
    const dyNorm = (event.clientY - drag.startY) / s.heightPx;
    if (drag.mode === "move") {
      const nextDisplay = {
        x: Math.max(0, Math.min(1 - startDisplay.w, startDisplay.x + dxNorm)),
        y: Math.max(0, Math.min(1 - startDisplay.h, startDisplay.y + dyNorm)),
        w: startDisplay.w,
        h: startDisplay.h,
      };
      const raw = displayRectToPageRect(nextDisplay, geometry);
      const w = drag.startRect[2] - drag.startRect[0];
      const h = drag.startRect[3] - drag.startRect[1];
      const x0 = snap(raw[0], snapToGrid);
      const y0 = snap(raw[1], snapToGrid);
      onChange(clampRect([x0, y0, x0 + w, y0 + h], geometry, minWidthPt, minHeightPt));
      return;
    }
    const minWNorm = minWidthPt / displayed.width;
    const minHNorm = minHeightPt / displayed.height;
    const nextDisplay = {
      x: startDisplay.x,
      y: startDisplay.y,
      w: Math.max(minWNorm, Math.min(1 - startDisplay.x, startDisplay.w + dxNorm)),
      h: Math.max(minHNorm, Math.min(1 - startDisplay.y, startDisplay.h + dyNorm)),
    };
    const raw = displayRectToPageRect(nextDisplay, geometry);
    const snapped: [number, number, number, number] = [
      snap(raw[0], snapToGrid),
      snap(raw[1], snapToGrid),
      snap(raw[2], snapToGrid),
      snap(raw[3], snapToGrid),
    ];
    onChange(clampRect(snapped, geometry, minWidthPt, minHeightPt));
  };

  const endDrag = () => {
    dragRef.current = null;
    setDragging(false);
  };

  const handleKeyDown = (event: React.KeyboardEvent) => {
    const step = event.shiftKey ? GRID_PT * 2 : snapToGrid ? GRID_PT : 2;
    let dx = 0;
    let dy = 0;
    if (event.key === "ArrowLeft") dx = -step;
    else if (event.key === "ArrowRight") dx = step;
    else if (event.key === "ArrowUp") dy = step;
    else if (event.key === "ArrowDown") dy = -step;
    else return;
    event.preventDefault();
    onChange(clampRect([rect[0] + dx, rect[1] + dy, rect[2] + dx, rect[3] + dy], geometry, minWidthPt, minHeightPt));
  };

  const badgeTop = display.y < 0.08 ? "calc(100% + 4px)" : "auto";
  const badgeBottom = display.y < 0.08 ? "auto" : "calc(100% + 4px)";

  const coordsText = `${label ? `${label} · ` : ""}(${Math.round(rect[0])}, ${Math.round(rect[1])}, ${Math.round(widthPt)}×${Math.round(heightPt)} pt)`;

  return (
    <div ref={rootRef} className="absolute inset-0" data-testid="form-design-overlay" style={{ pointerEvents: "none" }}>
      <div
        role="button"
        tabIndex={0}
        data-testid="form-design-box"
        aria-label={coordsText}
        onPointerDown={(event) => startDrag(event, "move")}
        onPointerMove={handleMove}
        onPointerUp={endDrag}
        onPointerCancel={endDrag}
        onKeyDown={handleKeyDown}
        style={{
          position: "absolute",
          left: `${display.x * 100}%`,
          top: `${display.y * 100}%`,
          width: `${display.w * 100}%`,
          height: `${display.h * 100}%`,
          border: `2px ${dragging ? "solid" : "dashed"} ${stroke}`,
          background: `color-mix(in srgb, ${stroke} 16%, transparent)`,
          pointerEvents: "auto",
          touchAction: "none",
          cursor: "move",
          boxSizing: "border-box",
        }}
      >
        <span
          data-testid="form-design-coords"
          style={{
            position: "absolute",
            left: 0,
            top: badgeTop,
            bottom: badgeBottom,
            background: stroke,
            color: "#ffffff",
            fontSize: 10,
            lineHeight: 1.2,
            padding: "2px 6px",
            borderRadius: 4,
            whiteSpace: "nowrap",
            pointerEvents: "none",
          }}
        >
          {coordsText}
        </span>
        <span
          role="presentation"
          data-testid="form-design-resize"
          onPointerDown={(event) => startDrag(event, "resize")}
          onPointerMove={handleMove}
          onPointerUp={endDrag}
          onPointerCancel={endDrag}
          style={{
            position: "absolute",
            right: -6,
            bottom: -6,
            width: 12,
            height: 12,
            borderRadius: 2,
            background: stroke,
            border: "1px solid #ffffff",
            cursor: "nwse-resize",
            touchAction: "none",
          }}
        />
      </div>
    </div>
  );
}
