//! Pure TypeScript citation formatting, bibliography upsert, and BibTeX export.

import type { Block, CitationEntry, CitationStyle } from "../../lib/office-types";
import { defaultParaProps } from "../../lib/office-types";
import { emptyRun } from "./runs";

function primarySurname(authors: string): string {
  const first = authors.split(/[;&]|\s+and\s+/i)[0]?.trim() ?? authors.trim();
  const comma = first.indexOf(",");
  if (comma > 0) {
    const last = first.slice(0, comma).trim();
    if (last) return last;
  }
  const parts = first.split(/\s+/).filter(Boolean);
  return parts[parts.length - 1] ?? first;
}

/** Formats an in-text citation marker for APA, IEEE, or MLA. */
export function formatInTextCitation(entry: CitationEntry, index1Based: number, style: CitationStyle = "apa"): string {
  const surname = primarySurname(entry.authors) || entry.key.trim();
  const multiple = /[;&]|\s+and\s+/i.test(entry.authors);
  const year = entry.year.trim();
  if (style === "ieee") return `[${index1Based}]`;
  if (style === "mla") return `(${surname})`;
  const label = multiple ? `${surname} et al.` : surname;
  return year ? `(${label}, ${year})` : `(${label})`;
}

/** Formats one bibliography entry line for APA, IEEE, or MLA. */
export function formatBibliographyLine(
  entry: CitationEntry,
  index1Based: number,
  style: CitationStyle = "apa",
): string {
  const authors = entry.authors.trim();
  const title = entry.title.trim();
  const year = entry.year.trim();
  const venue = entry.venue.trim();
  const url = entry.url.trim();
  if (style === "ieee") {
    const parts = [`[${index1Based}]`];
    if (authors) parts.push(`${authors},`);
    if (title) parts.push(`"${title},"`);
    if (venue) parts.push(`${venue},`);
    if (year) parts.push(`${year}.`);
    if (url) parts.push(url);
    return parts.join(" ");
  }
  if (style === "mla") {
    const parts: string[] = [];
    if (authors) parts.push(`${authors}.`);
    if (title) parts.push(`"${title}."`);
    if (venue) parts.push(`${venue},`);
    if (year) parts.push(`${year}.`);
    if (url) parts.push(url);
    return parts.join(" ");
  }
  const parts: string[] = [];
  if (authors) parts.push(`${authors}.`);
  if (year) parts.push(`(${year}).`);
  if (title) parts.push(`${title}.`);
  if (venue) parts.push(`${venue}.`);
  if (url) parts.push(url);
  return parts.join(" ");
}

/** Inserts or replaces the bibliography section matching `heading`. */
export function upsertBibliographyBlocks(
  blocks: Block[],
  citations: CitationEntry[],
  style: CitationStyle,
  heading: string,
): Block[] {
  const headingLabel = heading.trim() || "References";
  const next = [...blocks];
  const existingIdx = next.findIndex((block) => {
    if (block.type !== "paragraph" || !/^Heading[1-6]$/i.test(block.props.style)) return false;
    const text = block.runs
      .map((r) => r.text)
      .join("")
      .trim()
      .toLowerCase();
    return text === headingLabel.toLowerCase();
  });

  const section: Block[] =
    citations.length === 0
      ? []
      : [
          {
            type: "paragraph",
            props: { ...defaultParaProps(), style: "Heading1" },
            runs: [{ ...emptyRun(headingLabel), bold: true }],
          },
          ...citations.map(
            (entry, idx): Block => ({
              type: "paragraph",
              props: { ...defaultParaProps(), indentLeftPt: 24, firstLinePt: -24, spaceAfterPt: 4 },
              runs: [emptyRun(formatBibliographyLine(entry, idx + 1, style))],
            }),
          ),
        ];

  if (existingIdx >= 0) {
    let endIdx = existingIdx + 1;
    while (endIdx < next.length) {
      const candidate = next[endIdx]!;
      if (candidate.type === "paragraph" && /^Heading[1-6]$/i.test(candidate.props.style)) break;
      if (candidate.type === "pageBreak" || candidate.type === "sectionBreak") break;
      endIdx += 1;
    }
    next.splice(existingIdx, endIdx - existingIdx, ...section);
    return next;
  }
  return [...next, ...section];
}

function escapeBibtex(value: string): string {
  return value.replace(/\\/g, "\\\\").replace(/\{/g, "\\{").replace(/\}/g, "\\}");
}

/** Exports citations to a BibTeX string. */
export function exportBibtex(citations: CitationEntry[]): string {
  return citations
    .map((entry) => {
      const bibKind = entry.kind === "book" ? "book" : entry.kind === "conference" ? "inproceedings" : "article";
      const lines = [`@${bibKind}{${entry.key || entry.id},`];
      if (entry.authors.trim()) lines.push(`  author = {${escapeBibtex(entry.authors.trim())}},`);
      if (entry.title.trim()) lines.push(`  title = {${escapeBibtex(entry.title.trim())}},`);
      if (entry.venue.trim()) {
        const venueKey = bibKind === "book" ? "publisher" : bibKind === "inproceedings" ? "booktitle" : "journal";
        lines.push(`  ${venueKey} = {${escapeBibtex(entry.venue.trim())}},`);
      }
      if (entry.year.trim()) lines.push(`  year = {${escapeBibtex(entry.year.trim())}},`);
      if (entry.url.trim()) lines.push(`  url = {${escapeBibtex(entry.url.trim())}},`);
      lines.push("}");
      return lines.join("\n");
    })
    .join("\n\n");
}
