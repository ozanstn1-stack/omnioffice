import { render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { TabletMasterDetail } from "./tablet-master-detail";

let mockTablet = false;
vi.mock("../lib/viewport", () => ({
  useTabletLayout: () => mockTablet,
}));

describe("TabletMasterDetail layout", () => {
  beforeEach(() => {
    mockTablet = false;
  });

  it("stacks master and detail vertically on phone viewports", () => {
    const { container } = render(<TabletMasterDetail master={<div>List</div>} detail={<div>Detail</div>} />);
    expect(container.querySelector('[data-layout="tablet-master-detail"]')).toBeNull();
    expect(screen.getByText("List")).toBeTruthy();
    expect(screen.getByText("Detail")).toBeTruthy();
  });

  it("renders a two-column master-detail grid on tablet viewports", () => {
    mockTablet = true;
    const { container } = render(<TabletMasterDetail master={<div>List</div>} detail={<div>Detail</div>} />);
    const grid = container.querySelector('[data-layout="tablet-master-detail"]');
    expect(grid).not.toBeNull();
    expect(screen.getByText("List")).toBeTruthy();
    expect(screen.getByText("Detail")).toBeTruthy();
  });
});
