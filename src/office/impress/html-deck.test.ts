import { describe, expect, it } from "vitest";
import { newDeck } from "../../lib/office-types";
import { deckToStandaloneHtml } from "./html-deck";

describe("Impress offline HTML5 deck export", () => {
  it("embeds non-hidden slides with zero external URLs and escapes script tags", () => {
    const deck = newDeck("Demo </script><script>alert(1)</script>");
    deck.slides[0]!.notes = "Note </script> safe";
    deck.slides.push({ ...deck.slides[0]!, id: "s2", hidden: true, notes: "Hidden note" });
    deck.slides.push({ ...deck.slides[0]!, id: "s3", hidden: false, notes: "Visible two" });

    const html = deckToStandaloneHtml(deck);
    expect(html).toContain("<!DOCTYPE html>");
    expect(html).not.toContain("</script><script>alert(1)");
    expect(html).toContain("Visible two");
    expect(html).not.toContain("Hidden note");
    const nonSvgUrls = (html.match(/https?:\/\/[^\s"'<>]+/g) ?? []).filter(
      (u) => !u.startsWith("http://www.w3.org/2000/svg"),
    );
    expect(nonSvgUrls).toEqual([]);
  });
});
