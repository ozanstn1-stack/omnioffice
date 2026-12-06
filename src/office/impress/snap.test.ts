import { describe, expect, it } from "vitest";
import { computeSnap, SNAP_THRESHOLD_PT } from "./snap";

const SLIDE = { widthPt: 960, heightPt: 540 };

describe("Impress smart alignment snap guides", () => {
  it("snaps object centers to slide center within 6pt and emits spanning guides", () => {
    const res = computeSnap({ x: 433, y: 217, w: 100, h: 100 }, [], SLIDE);
    expect(res.x).toBe(430);
    expect(res.y).toBe(220);
    expect(res.guides).toEqual([
      { axis: "x", pos: 480, from: 0, to: 540 },
      { axis: "y", pos: 270, from: 0, to: 960 },
    ]);
  });

  it("respects threshold boundary (<= 6 snaps, > 6 leaves unmoved)", () => {
    const exact = computeSnap({ x: 6, y: 100, w: 100, h: 80 }, [], SLIDE, SNAP_THRESHOLD_PT);
    expect(exact.x).toBe(0);
    expect(exact.guides.find((g) => g.axis === "x")?.pos).toBe(0);

    const outside = computeSnap({ x: 7, y: 100, w: 100, h: 80 }, [], SLIDE, SNAP_THRESHOLD_PT);
    expect(outside.x).toBe(7);
    expect(outside.guides).toHaveLength(0);
  });

  it("snaps to sibling left/right edges and centers with merged spans", () => {
    const sibling = { id: "s1", x: 100, y: 60, w: 200, h: 120 };
    const res = computeSnap({ x: 304, y: 200, w: 80, h: 60 }, [sibling], SLIDE);
    // moving.x (304) snaps to sibling right edge (300)
    expect(res.x).toBe(300);
    expect(res.y).toBe(200);
    expect(res.guides).toEqual([{ axis: "x", pos: 300, from: 60, to: 260 }]);
  });
});
