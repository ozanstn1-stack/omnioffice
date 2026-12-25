import { describe, expect, it } from "vitest";
import { newDeck } from "../../lib/office-types";
import { deckToStandaloneHtml } from "./html-deck";

describe("Impress offline HTML5 deck export 2.0", () => {
  it("embeds non-hidden slides with zero external URLs and escapes script tags", () => {
    const deck = newDeck("Demo </script><script>alert(1)</script>");
    deck.slides[0]!.notes = "Note </script> safe";
    deck.slides.push({ ...deck.slides[0]!, id: "s2", hidden: true, notes: "Hidden note" });
    deck.slides.push({ ...deck.slides[0]!, id: "s3", hidden: false, notes: "Visible two", transition: "wipe" });

    const html = deckToStandaloneHtml(deck);
    expect(html).toContain("<!DOCTYPE html>");
    expect(html).not.toContain("</script><script>alert(1)");
    expect(html).toContain("Visible two");
    expect(html).not.toContain("Hidden note");
    expect(html).toContain('id="overview"');
    expect(html).toContain('id="timer"');
    expect(html).toContain('id="laserDot"');
    expect(html).toContain("tx-wipe");
    expect(html).toContain("#slide-");
    const nonSvgUrls = (html.match(/https?:\/\/[^\s"'<>]+/g) ?? []).filter(
      (u) => !u.startsWith("http://www.w3.org/2000/svg"),
    );
    expect(nonSvgUrls).toEqual([]);
  });

  it("inherits slide master background and master branding objects into exported SVGs", () => {
    const deck = newDeck("Master Deck");
    deck.masters = [
      {
        id: "m1",
        name: "Brand",
        theme: "slate",
        background: "#112233",
        objects: [
          {
            id: "bar",
            kind: "rect",
            x: 0,
            y: 0,
            w: 960,
            h: 12,
            rotation: 0,
            z: 0,
            text: null,
            image: null,
            style: { fill: "#ff5500", stroke: null, strokeWidthPt: 0, opacity: 1, cornerRadiusPt: 0, shadow: false },
            line: null,
            table: null,
            chart: null,
            groupId: null,
            name: "Top Bar",
          },
        ],
        layouts: [],
      },
    ];
    deck.slides[0]!.masterId = "m1";
    deck.slides[0]!.background = null;
    deck.footer = {
      enabled: true,
      showText: true,
      text: "OmniCorp",
      showDate: false,
      dateText: "",
      showSlideNumber: true,
    };

    const html = deckToStandaloneHtml(deck);
    expect(html).toContain("#112233");
    expect(html).toContain("#ff5500");
    expect(html).toContain("OmniCorp");
  });
});
