import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { newDeck, newSlideMaster } from "../../lib/office-types";
import { SlideMasterEditor } from "./SlideMasterEditor";

describe("SlideMasterEditor", () => {
  it("renders master editor, adds a branding object, and applies master to all slides", () => {
    let deck = newDeck("Brand Deck");
    deck.masters = [newSlideMaster("Corporate")];
    deck.slides.push({ ...deck.slides[0]!, id: "slide-2" });
    const update = vi.fn((mutate: (d: typeof deck) => typeof deck) => {
      deck = mutate(deck);
    });

    const { rerender } = render(
      <SlideMasterEditor deck={deck} slide={deck.slides[0]!} update={update} onClose={vi.fn()} onUseLayout={vi.fn()} />,
    );

    expect(screen.getByTestId("slide-master-editor")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: /Top Accent Bar/i }));
    expect(update).toHaveBeenCalled();
    expect(deck.masters[0]!.objects.length).toBeGreaterThanOrEqual(1);

    rerender(
      <SlideMasterEditor deck={deck} slide={deck.slides[0]!} update={update} onClose={vi.fn()} onUseLayout={vi.fn()} />,
    );
    fireEvent.click(screen.getByRole("button", { name: /Apply to all/i }));
    expect(deck.slides.every((s) => s.masterId === deck.masters?.[0]?.id)).toBe(true);
  });
});
