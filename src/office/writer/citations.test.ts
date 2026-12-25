import { describe, expect, it } from "vitest";
import type { CitationEntry } from "../../lib/office-types";
import { exportBibtex, formatBibliographyLine, formatInTextCitation, upsertBibliographyBlocks } from "./citations";

const sample: CitationEntry[] = [
  {
    id: "c1",
    key: "knuth1984",
    kind: "article",
    authors: "Knuth, Donald E.",
    title: "Literate Programming",
    year: "1984",
    venue: "The Computer Journal",
    url: "https://example.org/lp",
  },
  {
    id: "c2",
    key: "turing1950",
    kind: "article",
    authors: "Turing, Alan M. and Church, Alonzo",
    title: "Computing Machinery",
    year: "1950",
    venue: "Mind",
    url: "",
  },
];

describe("Writer citations", () => {
  it("formats APA, IEEE, and MLA in-text citations", () => {
    expect(formatInTextCitation(sample[0]!, 1, "apa")).toBe("(Knuth, 1984)");
    expect(formatInTextCitation(sample[1]!, 2, "apa")).toBe("(Turing et al., 1950)");
    expect(formatInTextCitation(sample[0]!, 1, "ieee")).toBe("[1]");
    expect(formatInTextCitation(sample[0]!, 1, "mla")).toBe("(Knuth)");
  });

  it("formats bibliography lines and upserts idempotently", () => {
    expect(formatBibliographyLine(sample[0]!, 1, "ieee")).toContain('[1] Knuth, Donald E., "Literate Programming,"');
    const first = upsertBibliographyBlocks([], sample, "apa", "References");
    expect(first).toHaveLength(3);
    const updated = upsertBibliographyBlocks(first, [sample[0]!], "ieee", "References");
    expect(updated).toHaveLength(2);
    expect(updated[1]!.type === "paragraph" ? updated[1]!.runs[0]!.text : "").toContain("[1]");
  });

  it("exports valid BibTeX entries", () => {
    const bib = exportBibtex(sample);
    expect(bib).toContain("@article{knuth1984,");
    expect(bib).toContain("author = {Knuth, Donald E.},");
    expect(bib).toContain("year = {1984},");
  });
});
