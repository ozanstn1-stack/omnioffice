import { describe, expect, it } from "vitest";
import type { Block } from "../../lib/office-types";
import { changeHeadingLevel, extractOutline, moveOutlineSection, sectionEndIndex } from "./outline";

function heading(level: number, text: string): Block {
  return {
    type: "paragraph",
    props: {
      style: `Heading${level}`,
      align: "left",
      lineSpacing: 1.2,
      spaceBeforePt: 0,
      spaceAfterPt: 0,
      indentLeftPt: 0,
      indentRightPt: 0,
      firstLinePt: 0,
      list: null,
      pageBreakBefore: false,
    },
    runs: [
      {
        text,
        bold: true,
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
  };
}

function para(text: string): Block {
  return {
    type: "paragraph",
    props: {
      style: "Normal",
      align: "left",
      lineSpacing: 1.2,
      spaceBeforePt: 0,
      spaceAfterPt: 0,
      indentLeftPt: 0,
      indentRightPt: 0,
      firstLinePt: 0,
      list: null,
      pageBreakBefore: false,
    },
    runs: [
      {
        text,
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
  };
}

describe("Writer Outline helpers", () => {
  it("extracts headings with section word counts and end indices", () => {
    const blocks = [
      heading(1, "Intro"),
      para("one two three"),
      heading(2, "Scope"),
      para("four five"),
      heading(1, "Outro"),
      para("six"),
    ];
    expect(sectionEndIndex(blocks, 0)).toBe(4);
    expect(sectionEndIndex(blocks, 2)).toBe(4);
    const outline = extractOutline(blocks, []);
    expect(outline.map((n) => [n.text, n.level, n.wordCount])).toEqual([
      ["Intro", 1, 7],
      ["Scope", 2, 3],
      ["Outro", 1, 2],
    ]);
  });

  it("reorders heading sections safely and guards subtree drops", () => {
    const blocks = [heading(1, "A"), para("body A"), heading(2, "A1"), heading(1, "B"), para("body B")];
    // Dropping A inside its own subtree (index 2) is a no-op
    expect(moveOutlineSection(blocks, 0, 2)).toBe(blocks);
    // Moving B before A moves both B and body B
    const moved = moveOutlineSection(blocks, 3, 0);
    expect(moved.map((b) => (b.type === "paragraph" ? b.runs[0]!.text : ""))).toEqual([
      "B",
      "body B",
      "A",
      "body A",
      "A1",
    ]);
  });

  it("promotes and demotes headings clamped to H1..H6", () => {
    const blocks = [heading(1, "Top"), heading(6, "Deep")];
    const p1 = changeHeadingLevel(blocks, 0, -1);
    expect(p1).toBe(blocks);
    const d1 = changeHeadingLevel(blocks, 0, 1);
    expect(d1[0]!.type === "paragraph" ? d1[0]!.props.style : "").toBe("Heading2");
    const d2 = changeHeadingLevel(blocks, 1, 1);
    expect(d2).toBe(blocks);
    const p2 = changeHeadingLevel(blocks, 1, -1);
    expect(p2[1]!.type === "paragraph" ? p2[1]!.props.style : "").toBe("Heading5");
  });
});
