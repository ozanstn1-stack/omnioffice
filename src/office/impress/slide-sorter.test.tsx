import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { newDeck } from "../../lib/office-types";
import { THEMES } from "./presets";
import { SlideSorterView } from "./SlideSorterView";

describe("SlideSorterView 2.0", () => {
  it("renders quick actions and invokes duplicate, hide, move, and delete handlers", () => {
    const deck = newDeck("Deck");
    deck.slides[0]!.notes = "Speaker tip";
    deck.slides.push({ ...deck.slides[0]!, id: "s2", notes: "", hidden: false });
    const onMove = vi.fn();
    const onDuplicate = vi.fn();
    const onToggleHidden = vi.fn();
    const onDelete = vi.fn();
    const dragRef = { current: null };
    const dropRef = { current: null };

    render(
      <SlideSorterView
        deck={deck}
        theme={THEMES[0]!}
        slideIndex={0}
        dropIndex={null}
        sorterDragRef={dragRef}
        dropIndexRef={dropRef}
        onSetDropIndex={vi.fn()}
        onSelect={vi.fn()}
        onOpenNormal={vi.fn()}
        onAdd={vi.fn()}
        onDuplicate={onDuplicate}
        onDelete={onDelete}
        onMove={onMove}
        onToggleHidden={onToggleHidden}
      />,
    );

    expect(screen.getByTestId("slide-sorter-view")).toBeTruthy();
    const dupButtons = screen.getAllByRole("button", { name: /Duplicate|Çoğalt|sorterDuplicate/i });
    fireEvent.click(dupButtons[0]!);
    expect(onDuplicate).toHaveBeenCalledWith(0);

    const hideButtons = screen.getAllByRole("button", { name: /Hide|Gizle|sorterHide/i });
    fireEvent.click(hideButtons[1]!);
    expect(onToggleHidden).toHaveBeenCalledWith(1);

    const deleteButtons = screen.getAllByRole("button", { name: /Delete|Sil/i });
    fireEvent.click(deleteButtons[1]!);
    expect(onDelete).toHaveBeenCalledWith(1);

    const rightButtons = screen.getAllByRole("button", { name: /Move right|Sağa|sorterMoveRight/i });
    fireEvent.click(rightButtons[0]!);
    expect(onMove).toHaveBeenCalledWith(0, 1);
  });
});
