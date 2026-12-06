/** Smart alignment snap calculation and visual guide line generation for Impress drag moves. */

export const SNAP_THRESHOLD_PT = 6;

export interface SnapRect {
  id?: string;
  x: number;
  y: number;
  w: number;
  h: number;
}

export interface SnapGuide {
  axis: "x" | "y";
  pos: number;
  from: number;
  to: number;
}

export interface SnapResult {
  x: number;
  y: number;
  guides: SnapGuide[];
}

interface AxisTarget {
  pos: number;
  from: number;
  to: number;
}

function snapAxis(
  coord: number,
  size: number,
  crossStart: number,
  crossEnd: number,
  candidates: AxisTarget[],
  threshold: number,
): { snapped: number; matchedPos: number | null; spanFrom: number; spanTo: number } {
  const anchors = [0, size / 2, size];
  let bestDelta = threshold + 1e-6;
  let snapped = coord;
  let matchedPos: number | null = null;

  for (const offset of anchors) {
    const cur = coord + offset;
    for (const candidate of candidates) {
      const delta = Math.abs(cur - candidate.pos);
      if (delta < bestDelta) {
        bestDelta = delta;
        snapped = candidate.pos - offset;
        matchedPos = candidate.pos;
      }
    }
  }

  if (matchedPos === null) {
    return { snapped: coord, matchedPos: null, spanFrom: crossStart, spanTo: crossEnd };
  }

  let spanFrom = crossStart;
  let spanTo = crossEnd;
  for (const offset of anchors) {
    if (Math.abs(snapped + offset - matchedPos) < 0.05) {
      for (const candidate of candidates) {
        if (Math.abs(candidate.pos - matchedPos) < 0.05) {
          spanFrom = Math.min(spanFrom, candidate.from);
          spanTo = Math.max(spanTo, candidate.to);
        }
      }
    }
  }
  return { snapped, matchedPos, spanFrom, spanTo };
}

export function computeSnap(
  moving: SnapRect,
  targets: SnapRect[],
  slideSize: { widthPt: number; heightPt: number },
  threshold = SNAP_THRESHOLD_PT,
): SnapResult {
  const xCandidates: AxisTarget[] = [
    { pos: 0, from: 0, to: slideSize.heightPt },
    { pos: slideSize.widthPt / 2, from: 0, to: slideSize.heightPt },
    { pos: slideSize.widthPt, from: 0, to: slideSize.heightPt },
  ];
  const yCandidates: AxisTarget[] = [
    { pos: 0, from: 0, to: slideSize.widthPt },
    { pos: slideSize.heightPt / 2, from: 0, to: slideSize.widthPt },
    { pos: slideSize.heightPt, from: 0, to: slideSize.widthPt },
  ];

  for (const target of targets) {
    xCandidates.push(
      { pos: target.x, from: target.y, to: target.y + target.h },
      { pos: target.x + target.w / 2, from: target.y, to: target.y + target.h },
      { pos: target.x + target.w, from: target.y, to: target.y + target.h },
    );
    yCandidates.push(
      { pos: target.y, from: target.x, to: target.x + target.w },
      { pos: target.y + target.h / 2, from: target.x, to: target.x + target.w },
      { pos: target.y + target.h, from: target.x, to: target.x + target.w },
    );
  }

  const xFit = snapAxis(moving.x, moving.w, moving.y, moving.y + moving.h, xCandidates, threshold);
  const yFit = snapAxis(moving.y, moving.h, xFit.snapped, xFit.snapped + moving.w, yCandidates, threshold);

  // Expand vertical guide span using final snapped Y position.
  const guides: SnapGuide[] = [];
  if (xFit.matchedPos !== null) {
    let from = Math.min(xFit.spanFrom, yFit.snapped);
    let to = Math.max(xFit.spanTo, yFit.snapped + moving.h);
    from = Math.max(0, from);
    to = Math.min(slideSize.heightPt, to);
    guides.push({ axis: "x", pos: xFit.matchedPos, from, to });
  }
  if (yFit.matchedPos !== null) {
    let from = Math.min(yFit.spanFrom, xFit.snapped);
    let to = Math.max(yFit.spanTo, xFit.snapped + moving.w);
    from = Math.max(0, from);
    to = Math.min(slideSize.widthPt, to);
    guides.push({ axis: "y", pos: yFit.matchedPos, from, to });
  }

  return { x: xFit.snapped, y: yFit.snapped, guides };
}
