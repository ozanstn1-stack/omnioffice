import { memo, useMemo } from "react";
import type { TextRunInfo } from "../../lib/api";
import { searchHighlightBoxes } from "../../lib/reader-search";
import type { PageGeometry } from "../../lib/types";
import { computeSpanScaleX, measureTextWidth, textLayerItems } from "../../lib/reader-text";

export const ReaderTextLayer = memo(function ReaderTextLayer({
  runs,
  geometry,
  width,
  searchQuery,
  matchCase,
  activeMatchOnPage,
}: {
  runs: readonly TextRunInfo[];
  geometry: PageGeometry;
  width: number;
  searchQuery?: string;
  matchCase?: boolean;
  activeMatchOnPage?: number | null;
}) {
  const items = useMemo(() => textLayerItems(runs, geometry, width), [runs, geometry, width]);
  const highlights = useMemo(
    () => (searchQuery ? searchHighlightBoxes(runs, geometry, width, searchQuery, Boolean(matchCase)) : []),
    [runs, geometry, width, searchQuery, matchCase],
  );
  if (items.length === 0 && highlights.length === 0) return null;
  return (
    <div
      className="reader-text-layer absolute inset-0 overflow-hidden"
      style={{ lineHeight: 1, userSelect: "text", WebkitUserSelect: "text" }}
    >
      {highlights.length > 0 ? (
        <div
          className="pointer-events-none select-none absolute inset-0"
          style={{ userSelect: "none", WebkitUserSelect: "none" }}
          aria-hidden="true"
        >
          {highlights.map((box, index) => {
            const active = box.matchIndex === activeMatchOnPage;
            return (
              <mark
                key={index}
                data-reader-hit="true"
                data-active={active ? "true" : undefined}
                style={{
                  position: "absolute",
                  left: box.left,
                  top: box.top,
                  width: box.width,
                  height: box.height,
                  borderRadius: 2,
                  background: active ? "rgba(249, 115, 22, 0.55)" : "rgba(250, 204, 21, 0.38)",
                  outline: active ? "1.5px solid rgba(234, 88, 12, 0.9)" : undefined,
                }}
              />
            );
          })}
        </div>
      ) : null}
      {items.map((item, index) => {
        const measured = measureTextWidth(item.text, item.fontSize);
        const scaleX = measured ? computeSpanScaleX(measured, item.width) : 1;
        return (
          <span
            key={index}
            className="reader-text-span"
            style={{
              left: item.left,
              top: item.top,
              width: measured ? undefined : item.width,
              height: item.height,
              fontSize: item.fontSize,
              lineHeight: `${item.height}px`,
              transform: scaleX !== 1 ? `scaleX(${scaleX})` : undefined,
            }}
          >
            {item.text}
          </span>
        );
      })}
    </div>
  );
});
