/**
 * Writer document outline helpers: extract heading tree with section word
 * counts, drag-and-drop section reordering, and heading level promote/demote.
 */
import type { Block, TocEntry } from "../../lib/office-types";
import { runsText } from "./runs";
import { pageOfBlock, type PageLayout } from "./pagination";

export interface OutlineNode extends TocEntry {
  wordCount: number;
  endIndex: number;
}

function headingLevel(block: Block | undefined): number | null {
  if (!block || block.type !== "paragraph") return null;
  const match = /^Heading([1-6])$/.exec(block.props.style);
  return match ? Number(match[1]) : null;
}

function blockWordCount(block: Block): number {
  if (block.type === "paragraph") {
    const text = runsText(block.runs).trim();
    return text ? text.split(/\s+/).length : 0;
  }
  if (block.type === "table") {
    let total = 0;
    for (const row of block.table.rows) {
      for (const cell of row.cells) {
        for (const inner of cell.blocks) total += blockWordCount(inner);
      }
    }
    return total;
  }
  return 0;
}

/** Finds the exclusive end block index of the section headed at `start`. */
export function sectionEndIndex(blocks: Block[], start: number): number {
  const level = headingLevel(blocks[start]);
  if (level === null) return start + 1;
  let end = start + 1;
  while (end < blocks.length) {
    const nextLevel = headingLevel(blocks[end]);
    if (nextLevel !== null && nextLevel <= level) break;
    end += 1;
  }
  return end;
}

export function extractOutline(blocks: Block[], pages: PageLayout[]): OutlineNode[] {
  const entries: OutlineNode[] = [];
  blocks.forEach((block, index) => {
    const level = headingLevel(block);
    if (level === null || block.type !== "paragraph") return;
    const endIndex = sectionEndIndex(blocks, index);
    let words = 0;
    for (let i = index; i < endIndex; i += 1) words += blockWordCount(blocks[i]!);
    entries.push({
      text: runsText(block.runs).trim() || `Heading ${index + 1}`,
      level,
      page: pageOfBlock(pages, index),
      anchor: index,
      wordCount: words,
      endIndex,
    });
  });
  return entries;
}

/**
 * Moves the heading section starting at `fromIndex` so it sits before `toIndex`
 * (or after `toIndex`'s section when moving downward). Guards against dropping
 * a parent section inside its own subtree.
 */
export function moveOutlineSection(blocks: Block[], fromIndex: number, toIndex: number): Block[] {
  if (fromIndex === toIndex || fromIndex < 0 || fromIndex >= blocks.length) return blocks;
  if (headingLevel(blocks[fromIndex]) === null) return blocks;
  const fromEnd = sectionEndIndex(blocks, fromIndex);
  if (toIndex >= fromIndex && toIndex < fromEnd) return blocks;
  const clampedTarget = Math.max(0, Math.min(blocks.length, toIndex));
  const slice = blocks.slice(fromIndex, fromEnd);
  const rest = [...blocks.slice(0, fromIndex), ...blocks.slice(fromEnd)];
  let insertAt = clampedTarget;
  if (clampedTarget >= fromEnd) {
    insertAt = clampedTarget - slice.length;
  }
  insertAt = Math.max(0, Math.min(rest.length, insertAt));
  return [...rest.slice(0, insertAt), ...slice, ...rest.slice(insertAt)];
}

/** Promotes (`delta = -1`) or demotes (`delta = 1`) a heading between H1 and H6. */
export function changeHeadingLevel(blocks: Block[], headingIndex: number, delta: -1 | 1): Block[] {
  const block = blocks[headingIndex];
  const level = headingLevel(block);
  if (level === null || !block || block.type !== "paragraph") return blocks;
  const nextLevel = Math.max(1, Math.min(6, level + delta));
  if (nextLevel === level) return blocks;
  return blocks.map((candidate, idx) =>
    idx === headingIndex && candidate.type === "paragraph"
      ? { ...candidate, props: { ...candidate.props, style: `Heading${nextLevel}` } }
      : candidate,
  );
}
