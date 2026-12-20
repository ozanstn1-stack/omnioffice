import { describe, expect, it } from "vitest";
import {
  filterAnnotations,
  formatAnnotationsMarkdown,
  formatPageIndicator,
  normalizeAnnotationKind,
} from "./reader-notes-export";

describe("reader-notes-export", () => {
  const sample = [
    { page: 2, subtype: "Highlight", contents: "Key clause", hidden: false },
    { page: 1, subtype: "Underline", contents: "Deadline", hidden: false },
    { page: 2, subtype: "StrikeOut", contents: "Removed term", hidden: false },
    { page: 3, subtype: "Text", contents: "Check with legal", hidden: false },
    { page: 4, subtype: "Highlight", contents: "Hidden item", hidden: true },
  ];

  it("normalizes and filters annotations by kind and query", () => {
    expect(normalizeAnnotationKind("StrikeOut")).toBe("strike");
    expect(normalizeAnnotationKind("Text")).toBe("note");
    expect(filterAnnotations(sample, "all", "")).toHaveLength(4);
    expect(filterAnnotations(sample, "highlight", "")).toHaveLength(1);
    expect(filterAnnotations(sample, "all", "deadline")).toEqual([sample[1]]);
    expect(filterAnnotations(sample, "strike", "")).toEqual([sample[2]]);
  });

  it("formats grouped Markdown sorted by page", () => {
    const md = formatAnnotationsMarkdown(sample, "Contract Review");
    expect(md).toContain("# Contract Review");
    expect(md.indexOf("## Page 1")).toBeLessThan(md.indexOf("## Page 2"));
    expect(md).toContain("- **Text**: Check with legal");
    expect(md).not.toContain("Hidden item");
  });

  it("formats logical page labels alongside physical page numbers", () => {
    expect(formatPageIndicator(2, 10, ["i", "ii", "1"])).toBe("ii (2 / 10)");
    expect(formatPageIndicator(3, 10, ["1", "2", "3"])).toBe("3 / 10");
    expect(formatPageIndicator(1, 10, [])).toBe("1 / 10");
  });
});
