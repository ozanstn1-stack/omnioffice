import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { FormDesignOverlay } from "./FormDesignOverlay";

describe("FormDesignOverlay", () => {
  const geometry = { width: 595, height: 842, rotation: 0 };

  it("displays coordinates badge and nudges via keyboard respecting 8pt snap", () => {
    const onChange = vi.fn();
    render(
      <FormDesignOverlay
        geometry={geometry}
        rect={[72, 680, 272, 704]}
        onChange={onChange}
        snapToGrid
        label="ad_soyad"
      />,
    );

    expect(screen.getByTestId("form-design-coords").textContent).toContain("ad_soyad");
    expect(screen.getByTestId("form-design-coords").textContent).toContain("200×24 pt");

    const box = screen.getByTestId("form-design-box");
    fireEvent.keyDown(box, { key: "ArrowRight" });
    expect(onChange).toHaveBeenCalledWith([80, 680, 280, 704]);

    fireEvent.keyDown(box, { key: "ArrowDown", shiftKey: true });
    expect(onChange).toHaveBeenLastCalledWith([72, 664, 272, 688]);
  });

  it("moves and resizes smoothly via pointer drag and clamps within page bounds", () => {
    const onChange = vi.fn();
    const { getByTestId } = render(
      <FormDesignOverlay geometry={geometry} rect={[80, 600, 280, 640]} onChange={onChange} snapToGrid />,
    );

    const overlay = getByTestId("form-design-overlay");
    vi.spyOn(overlay, "getBoundingClientRect").mockReturnValue({
      x: 0,
      y: 0,
      left: 0,
      top: 0,
      right: 595,
      bottom: 842,
      width: 595,
      height: 842,
      toJSON: () => ({}),
    });

    const box = getByTestId("form-design-box");
    fireEvent.pointerDown(box, { clientX: 100, clientY: 200, pointerId: 1 });
    fireEvent.pointerMove(box, { clientX: 117, clientY: 215, pointerId: 1 });
    fireEvent.pointerUp(box, { pointerId: 1 });

    // dx ≈ +17 -> snapped +16 (96), dy ≈ +15 down -> y0 ≈ 585 -> snapped 584
    const moved = onChange.mock.calls.at(-1)?.[0] as [number, number, number, number];
    expect(moved[0]).toBe(96);
    expect(moved[1]).toBe(584);
    expect(moved[2] - moved[0]).toBe(200);
    expect(moved[3] - moved[1]).toBe(40);

    const handle = getByTestId("form-design-resize");
    fireEvent.pointerDown(handle, { clientX: 280, clientY: 242, pointerId: 2 });
    fireEvent.pointerMove(handle, { clientX: 304, clientY: 258, pointerId: 2 });
    fireEvent.pointerUp(handle, { pointerId: 2 });

    const resized = onChange.mock.calls.at(-1)?.[0] as [number, number, number, number];
    expect(resized[2] - resized[0]).toBeGreaterThan(200);
    expect(resized[3] - resized[1]).toBeGreaterThan(40);
  });
});
