import { describe, expect, it } from "vitest";
import { newDeck, newParaBlock, newSlideObject, type Deck } from "../../lib/office-types";
import { findDeckMatches, replaceAllDeckMatches, replaceDeckMatch } from "./find-replace";

function sampleDeck(): Deck {
  const deck = newDeck("Search");
  const richFrame = {
    ...newSlideObject("text", 40, 40, 300, 100),
    id: "f1",
    text: {
      paragraphs: [
        {
          text: "Alpha Beta alpha",
          level: 0,
          bold: false,
          italic: false,
          underline: false,
          sizePt: 18,
          color: null,
          align: "left",
          bullet: false,
          runs: [
            {
              text: "Alpha ",
              bold: false,
              italic: false,
              underline: false,
              strike: false,
              color: null,
              highlight: null,
              font: null,
              sizePt: null,
              link: null,
              comment: null,
              superscript: false,
              subscript: false,
            },
            {
              text: "Beta",
              bold: true,
              italic: false,
              underline: false,
              strike: false,
              color: "#DC2626",
              highlight: null,
              font: null,
              sizePt: null,
              link: null,
              comment: null,
              superscript: false,
              subscript: false,
            },
            {
              text: " alpha",
              bold: false,
              italic: false,
              underline: false,
              strike: false,
              color: null,
              highlight: null,
              font: null,
              sizePt: null,
              link: null,
              comment: null,
              superscript: false,
              subscript: false,
            },
          ],
        },
      ],
      valign: "top",
      font: null,
      sizePt: 18,
      color: null,
      align: "left",
    },
  };
  const nestedChild = {
    ...newSlideObject("text", 50, 160, 200, 60),
    id: "child1",
    text: {
      paragraphs: [
        {
          text: "Nested beta item",
          level: 0,
          bold: false,
          italic: false,
          underline: false,
          sizePt: 14,
          color: null,
          align: "left",
          bullet: false,
          runs: [],
        },
      ],
      valign: "top",
      font: null,
      sizePt: 14,
      color: null,
      align: "left",
    },
  };
  const groupObj = {
    ...newSlideObject("group", 50, 160, 200, 60),
    id: "grp1",
    children: [nestedChild],
  };
  const tblObj = {
    ...newSlideObject("table", 50, 250, 400, 100),
    id: "tbl1",
    table: {
      rows: [
        {
          heightPt: null,
          header: false,
          cells: [
            {
              blocks: [newParaBlock("Normal", "Beta cell")],
              colspan: 1,
              rowspan: 1,
              background: null,
              align: "left",
              valign: "top",
              widthPt: null,
            },
          ],
        },
      ],
      columnWidthsPt: [400],
      borders: true,
      borderColor: "#cbd5e1",
      align: "left",
    },
  };
  deck.slides[0].objects = [richFrame, groupObj, tblObj];
  deck.slides[0].notes = "Speaker note for Beta.";
  return deck;
}

describe("Impress deck-wide Find & Replace", () => {
  it("finds matches in rich frames, nested groups, table cells, and notes with case option", () => {
    const deck = sampleDeck();
    const insensitive = findDeckMatches(deck, "beta", { matchCase: false, includeNotes: true });
    expect(insensitive.map((m) => m.target.kind)).toEqual(["frame", "frame", "table", "notes"]);
    expect(insensitive[1].target).toEqual({ kind: "frame", objectPath: ["grp1", "child1"], paragraphIndex: 0 });

    const sensitive = findDeckMatches(deck, "Beta", { matchCase: true, includeNotes: false });
    expect(sensitive.map((m) => m.target.kind)).toEqual(["frame", "table"]);
  });

  it("preserves rich run formatting on replaceDeckMatch", () => {
    const deck = sampleDeck();
    const matches = findDeckMatches(deck, "Beta", { matchCase: true });
    const next = replaceDeckMatch(deck, matches[0], "Omega");
    const p = next.slides[0].objects[0].text!.paragraphs[0];
    expect(p.text).toBe("Alpha Omega alpha");
    expect(p.runs[1].text).toBe("Omega");
    expect(p.runs[1].bold).toBe(true);
    expect(p.runs[1].color).toBe("#DC2626");
  });

  it("handles replaceAll including expanding replacements like a -> aa", () => {
    const deck = sampleDeck();
    const { deck: allReplaced, count } = replaceAllDeckMatches(deck, "alpha", "aa", { matchCase: false });
    expect(count).toBe(2);
    expect(allReplaced.slides[0].objects[0].text!.paragraphs[0].text).toBe("aa Beta aa");

    const { deck: expanded, count: countA } = replaceAllDeckMatches(allReplaced, "a", "aa", { matchCase: true });
    expect(countA).toBe(9);
    expect(expanded.slides[0].objects[0].text!.paragraphs[0].text).toBe("aaaa Betaa aaaa");
  });
});
