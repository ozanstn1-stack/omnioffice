import { describe, expect, it } from "vitest";
import { QUICK_HIGHLIGHT_COLORS, selectionRectsToPdfAnnotations } from "./reader-highlight";

describe("reader-highlight", () => {
  it("converts DOM selection client rects into merged top-left PDF highlight annotations", () => {
    const annots = selectionRectsToPdfAnnotations({
      page: 2,
      pageRect: { left: 100, top: 50, width: 500, height: 700 },
      geometry: { display_width_pt: 600, display_height_pt: 840 },
      color: QUICK_HIGHLIGHT_COLORS[0],
      clientRects: [
        { left: 150, top: 100, width: 80, height: 20 },
        { left: 232, top: 101, width: 60, height: 19 },
        { left: 90, top: 160, width: 100, height: 20 },
        { left: 120, top: 160, width: 1, height: 18 },
      ],
    });
    expect(annots).toHaveLength(2);
    expect(annots[0]).toMatchObject({
      kind: "highlight",
      page: 2,
      x: 60,
      y: 60,
      w: 170.4,
      h: 24,
      color: "#FDE047",
      opacity: 0.35,
    });
    expect(annots[1]).toMatchObject({
      kind: "highlight",
      page: 2,
      x: 0,
      y: 132,
      w: 108,
      h: 24,
    });
  });

  it("returns empty array for degenerate page bounds", () => {
    expect(
      selectionRectsToPdfAnnotations({
        page: 1,
        pageRect: { left: 0, top: 0, width: 0, height: 700 },
        geometry: { display_width_pt: 500, display_height_pt: 700 },
        color: "#FDE047",
        clientRects: [{ left: 10, top: 10, width: 50, height: 12 }],
      }),
    ).toEqual([]);
  });
});
