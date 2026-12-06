import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { newDeck, newSlide, newSlideObject, type Deck } from "../../lib/office-types";
import { ImpressFindBar } from "./ImpressFindBar";

function testDeck(): Deck {
  const deck = newDeck("Deck");
  const obj1 = {
    ...newSlideObject("text", 20, 20, 200, 80),
    id: "o1",
    text: {
      paragraphs: [
        {
          text: "Quarter One plan",
          level: 0,
          bold: false,
          italic: false,
          underline: false,
          sizePt: 18,
          color: null,
          align: "left",
          bullet: false,
          runs: [],
        },
      ],
      valign: "top",
      font: null,
      sizePt: 18,
      color: null,
      align: "left",
    },
  };
  deck.slides[0].objects = [obj1];
  const slide2 = { ...newSlide(), notes: "Follow-up one note" };
  deck.slides.push(slide2);
  return deck;
}

describe("ImpressFindBar UI", () => {
  it("finds across slides & notes, navigates matches, and toggles notes/case", () => {
    const onNavigate = vi.fn();
    render(<ImpressFindBar deck={testDeck()} onNavigate={onNavigate} onReplaceDeck={vi.fn()} onClose={vi.fn()} />);
    const input = screen.getByLabelText("Find in deck…");
    fireEvent.change(input, { target: { value: "one" } });
    expect(screen.getByText("1 / 2")).toBeTruthy();
    expect(onNavigate).toHaveBeenCalledWith(expect.objectContaining({ slideIndex: 0 }));

    fireEvent.click(screen.getByLabelText("Next match"));
    expect(screen.getByText("2 / 2")).toBeTruthy();
    expect(onNavigate).toHaveBeenLastCalledWith(expect.objectContaining({ slideIndex: 1, target: { kind: "notes" } }));

    fireEvent.click(screen.getByTitle("Notes"));
    expect(screen.getByText("1 / 1")).toBeTruthy();

    fireEvent.click(screen.getByTitle("Match case"));
    expect(screen.getByText("No matches")).toBeTruthy();
  });

  it("replaces single match and all matches with count feedback", () => {
    let deck = testDeck();
    const onReplaceDeck = vi.fn((next: Deck) => {
      deck = next;
    });
    const { rerender } = render(
      <ImpressFindBar
        deck={deck}
        initialReplace
        onNavigate={vi.fn()}
        onReplaceDeck={onReplaceDeck}
        onClose={vi.fn()}
      />,
    );
    fireEvent.change(screen.getByLabelText("Find in deck…"), { target: { value: "one" } });
    fireEvent.change(screen.getByLabelText("Replace with…"), { target: { value: "Two" } });
    fireEvent.click(screen.getByRole("button", { name: "Replace" }));

    expect(onReplaceDeck).toHaveBeenCalledTimes(1);
    expect(deck.slides[0].objects[0].text!.paragraphs[0].text).toBe("Quarter Two plan");

    rerender(
      <ImpressFindBar
        deck={deck}
        initialReplace
        onNavigate={vi.fn()}
        onReplaceDeck={onReplaceDeck}
        onClose={vi.fn()}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Replace all" }));
    expect(deck.slides[1].notes).toBe("Follow-up Two note");
    expect(screen.getByText("1 replaced")).toBeTruthy();
  });
});
