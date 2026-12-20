import { render } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { SparklineCell } from "./SparklineCell";

describe("SparklineCell", () => {
  it("renders line sparkline with optional markers", () => {
    const { container } = render(<SparklineCell values={[1, 4, -2, 6]} kind="line" showMarkers />);
    expect(container.querySelector("svg")).toHaveAttribute("data-sparkline-kind", "line");
    expect(container.querySelector("path")).not.toBeNull();
    expect(container.querySelectorAll("circle")).toHaveLength(4);
  });

  it("renders column and winLoss bars coloring negative values separately", () => {
    const col = render(<SparklineCell values={[3, -1, 5]} kind="column" color="#00f" negativeColor="#f00" />);
    const rects = col.container.querySelectorAll("rect");
    expect(rects).toHaveLength(3);
    expect(rects[1]).toHaveAttribute("fill", "#f00");

    const wl = render(<SparklineCell values={[10, -2, 0]} kind="winLoss" />);
    expect(wl.container.querySelector("svg")).toHaveAttribute("data-sparkline-kind", "winLoss");
    expect(wl.container.querySelectorAll("rect")).toHaveLength(3);
  });
});
