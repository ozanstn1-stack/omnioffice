import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { newDeck } from "../../lib/office-types";
import { ImpressArrangeBar } from "./ImpressArrangeBar";
import { PresenterPanel } from "./SlideshowChrome";
import { ThemePaletteDialog } from "./ThemePaletteDialog";
import { THEMES } from "./presets";

describe("Impress 10.0 components", () => {
  it("gates align and distribute buttons in ImpressArrangeBar by selection count", () => {
    const onAlign = vi.fn();
    const onDistribute = vi.fn();
    const { rerender } = render(<ImpressArrangeBar selectedCount={0} onAlign={onAlign} onDistribute={onDistribute} />);
    const buttons0 = screen.getAllByRole("button") as HTMLButtonElement[];
    expect(buttons0.every((b) => b.disabled)).toBe(true);

    rerender(<ImpressArrangeBar selectedCount={2} onAlign={onAlign} onDistribute={onDistribute} />);
    const buttons2 = screen.getAllByRole("button") as HTMLButtonElement[];
    expect(buttons2.slice(0, 6).every((b) => !b.disabled)).toBe(true);
    expect(buttons2.slice(6, 8).every((b) => b.disabled)).toBe(true);
    fireEvent.click(buttons2[0]!);
    expect(onAlign).toHaveBeenCalledWith("left");

    rerender(<ImpressArrangeBar selectedCount={3} onAlign={onAlign} onDistribute={onDistribute} />);
    const buttons3 = screen.getAllByRole("button") as HTMLButtonElement[];
    expect(buttons3.slice(6, 8).every((b) => !b.disabled)).toBe(true);
    fireEvent.click(buttons3[6]!);
    expect(onDistribute).toHaveBeenCalledWith("x");
  });

  it("controls PresenterPanel timer, shades, notes zoom, and quick jump", () => {
    const deck = newDeck("Show");
    deck.slides.push({ ...deck.slides[0]!, id: "s2", notes: "Second note" });
    const onTogglePause = vi.fn();
    const onResetTimer = vi.fn();
    const onToggleShade = vi.fn();
    const onJumpSlide = vi.fn();

    render(
      <PresenterPanel
        deck={deck}
        slide={deck.slides[0]!}
        nextSlide={deck.slides[1]}
        slideIndex={0}
        theme={THEMES[0]!}
        objectStyle={() => undefined}
        elapsedMs={65_000}
        onTogglePause={onTogglePause}
        onResetTimer={onResetTimer}
        onToggleShade={onToggleShade}
        onJumpSlide={onJumpSlide}
        onPrevious={vi.fn()}
        onNext={vi.fn()}
      />,
    );
    expect(screen.getByText("01:05")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: /pause/i }));
    expect(onTogglePause).toHaveBeenCalledTimes(1);
    fireEvent.click(screen.getByRole("button", { name: /reset/i }));
    expect(onResetTimer).toHaveBeenCalledTimes(1);

    const notes = screen.getByTestId("presenter-notes");
    expect(notes.style.fontSize).toBe("13px");
    fireEvent.click(screen.getByRole("button", { name: /larger|increase/i }));
    expect(notes.style.fontSize).toBe("15px");

    const jump = screen.getByTestId("presenter-quick-jump");
    fireEvent.click(jump.querySelectorAll("button")[1]!);
    expect(onJumpSlide).toHaveBeenCalledWith(1);
  });

  it("edits and saves custom theme palette in ThemePaletteDialog", () => {
    const onSave = vi.fn();
    const onReset = vi.fn();
    const onClose = vi.fn();
    render(
      <ThemePaletteDialog baseTheme={THEMES[0]!} initial={null} onSave={onSave} onReset={onReset} onClose={onClose} />,
    );
    expect(screen.getByTestId("theme-palette-dialog")).toBeTruthy();
    const colorInputs = screen.getByTestId("theme-palette-dialog").querySelectorAll('input[type="color"]');
    fireEvent.change(colorInputs[0]!, { target: { value: "#112233" } });
    fireEvent.click(screen.getByRole("button", { name: /save/i }));
    expect(onSave).toHaveBeenCalledWith(expect.objectContaining({ background: "#112233" }));
    expect(onClose).toHaveBeenCalled();
  });
});
