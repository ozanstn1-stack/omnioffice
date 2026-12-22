import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import type { Slide } from "../../lib/office-types";
import { ViewTab } from "./ImpressRibbonTabs";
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

  it("renders SVG and PNG export buttons in Impress ViewTab and invokes callbacks", () => {
    const onExportSvg = vi.fn();
    const onExportPng = vi.fn();
    render(
      <ViewTab view="normal" onView={vi.fn()} onStart={vi.fn()} onExportSvg={onExportSvg} onExportPng={onExportPng} />,
    );
    fireEvent.click(screen.getByRole("button", { name: /SVG/i }));
    fireEvent.click(screen.getByRole("button", { name: /PNG/i }));
    expect(onExportSvg).toHaveBeenCalledTimes(1);
    expect(onExportPng).toHaveBeenCalledTimes(1);
  });
});
