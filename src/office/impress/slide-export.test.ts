import { describe, expect, it } from "vitest";
import type { Slide } from "../../lib/office-types";
import { slideToSvg } from "./slide-export";

describe("slideToSvg", () => {
  it("produces valid escaped SVG with background, shapes, and text", () => {
    const slide = {
      id: "s1",
      background: "#f8fafc",
      notes: "",
      hidden: false,
      objects: [
        {
          id: "o1",
          kind: "rect",
          x: 40,
          y: 30,
          w: 300,
          h: 80,
          style: {
            fill: "#2563eb",
            stroke: "#1d4ed8",
            strokeWidthPt: 1,
            opacity: 1,
            cornerRadiusPt: 0,
            shadow: false,
          },
          text: {
            paragraphs: [
              {
                text: "Q4 <Report> & Plan",
                level: 0,
                bold: false,
                italic: false,
                underline: false,
                sizePt: null,
                color: null,
                align: "left",
              },
            ],
            valign: "top",
            font: null,
            sizePt: null,
            color: null,
            align: "left",
          },
        },
      ],
    } as unknown as Slide;

    const svg = slideToSvg(slide, 960, 540);
    expect(svg).toContain('viewBox="0 0 960 540"');
    expect(svg).toContain('fill="#f8fafc"');
    expect(svg).toContain("<rect ");
    expect(svg).toContain("Q4 &lt;Report&gt; &amp; Plan");
  });
});
