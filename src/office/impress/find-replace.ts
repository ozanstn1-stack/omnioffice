/** Deck-wide find & replace across text frames (including nested groups), tables and speaker notes. */
import type { Block, Deck, Run, Slide, SlideObject, TableData, TextFrame, TextParagraph } from "../../lib/office-types";

export interface ImpressFindOptions {
  matchCase?: boolean;
  includeNotes?: boolean;
}

export type ImpressMatchTarget =
  | { kind: "frame"; objectPath: string[]; paragraphIndex: number }
  | { kind: "table"; objectPath: string[]; rowIndex: number; cellIndex: number; blockIndex: number }
  | { kind: "notes" };

export interface ImpressMatch {
  slideIndex: number;
  target: ImpressMatchTarget;
  start: number;
  end: number;
  matchedText: string;
}

function paragraphText(paragraph: TextParagraph): string {
  return paragraph.runs.length > 0 ? paragraph.runs.map((r) => r.text).join("") : paragraph.text;
}

function findRanges(
  text: string,
  query: string,
  matchCase: boolean,
): Array<{ start: number; end: number; text: string }> {
  if (!query || !text) return [];
  const haystack = matchCase ? text : text.toLocaleLowerCase();
  const needle = matchCase ? query : query.toLocaleLowerCase();
  if (!needle) return [];
  const ranges: Array<{ start: number; end: number; text: string }> = [];
  let cursor = 0;
  while (cursor <= haystack.length - needle.length) {
    const idx = haystack.indexOf(needle, cursor);
    if (idx < 0) break;
    const end = idx + query.length;
    ranges.push({ start: idx, end, text: text.slice(idx, end) });
    cursor = Math.max(idx + needle.length, idx + 1);
  }
  return ranges;
}

function spliceRuns(runs: Run[], start: number, end: number, replacement: string): Run[] {
  const out: Run[] = [];
  let cursor = 0;
  let inserted = false;
  for (const run of runs) {
    const runStart = cursor;
    const runEnd = cursor + run.text.length;
    cursor = runEnd;
    if (runEnd <= start) {
      out.push(run);
      continue;
    }
    if (runStart >= end) {
      if (!inserted) {
        out.push({ ...run, text: replacement + run.text });
        inserted = true;
      } else {
        out.push(run);
      }
      continue;
    }
    const prefix = runStart < start ? run.text.slice(0, start - runStart) : "";
    const suffix = runEnd > end ? run.text.slice(end - runStart) : "";
    let middle = "";
    if (!inserted) {
      middle = replacement;
      inserted = true;
    }
    const nextText = `${prefix}${middle}${suffix}`;
    if (nextText.length > 0 || runs.length === 1) {
      out.push({ ...run, text: nextText });
    }
  }
  return out;
}

function replaceInParagraph(paragraph: TextParagraph, start: number, end: number, replacement: string): TextParagraph {
  if (paragraph.runs.length > 0) {
    const runs = spliceRuns(paragraph.runs, start, end, replacement);
    return { ...paragraph, runs, text: runs.map((r) => r.text).join("") };
  }
  return { ...paragraph, text: `${paragraph.text.slice(0, start)}${replacement}${paragraph.text.slice(end)}` };
}

function replaceInBlock(block: Block, start: number, end: number, replacement: string): Block {
  if (block.type !== "paragraph") return block;
  const runs = spliceRuns(block.runs, start, end, replacement);
  return { ...block, runs };
}

function mapObjectAtPath(
  objects: SlideObject[],
  path: string[],
  transform: (obj: SlideObject) => SlideObject,
): SlideObject[] {
  const [head, ...rest] = path;
  return objects.map((obj) => {
    if (obj.id !== head) return obj;
    if (rest.length === 0) return transform(obj);
    return obj.children ? { ...obj, children: mapObjectAtPath(obj.children, rest, transform) } : obj;
  });
}

export function findDeckMatches(deck: Deck, query: string, options: ImpressFindOptions = {}): ImpressMatch[] {
  if (!query) return [];
  const matchCase = Boolean(options.matchCase);
  const includeNotes = options.includeNotes !== false;
  const matches: ImpressMatch[] = [];

  const scanObjects = (slideIndex: number, objects: SlideObject[], parentPath: string[]) => {
    for (const obj of objects) {
      const objectPath = [...parentPath, obj.id];
      if (obj.text) {
        obj.text.paragraphs.forEach((paragraph, paragraphIndex) => {
          for (const hit of findRanges(paragraphText(paragraph), query, matchCase)) {
            matches.push({
              slideIndex,
              target: { kind: "frame", objectPath, paragraphIndex },
              start: hit.start,
              end: hit.end,
              matchedText: hit.text,
            });
          }
        });
      }
      if (obj.table) {
        obj.table.rows.forEach((row, rowIndex) => {
          row.cells.forEach((cell, cellIndex) => {
            cell.blocks.forEach((block, blockIndex) => {
              if (block.type !== "paragraph") return;
              const text = block.runs.map((r) => r.text).join("");
              for (const hit of findRanges(text, query, matchCase)) {
                matches.push({
                  slideIndex,
                  target: { kind: "table", objectPath, rowIndex, cellIndex, blockIndex },
                  start: hit.start,
                  end: hit.end,
                  matchedText: hit.text,
                });
              }
            });
          });
        });
      }
      if (obj.children && obj.children.length > 0) {
        scanObjects(slideIndex, obj.children, objectPath);
      }
    }
  };

  deck.slides.forEach((slide, slideIndex) => {
    scanObjects(slideIndex, slide.objects, []);
    if (includeNotes && slide.notes) {
      for (const hit of findRanges(slide.notes, query, matchCase)) {
        matches.push({ slideIndex, target: { kind: "notes" }, start: hit.start, end: hit.end, matchedText: hit.text });
      }
    }
  });
  return matches;
}

export function replaceDeckMatch(deck: Deck, match: ImpressMatch, replacement: string): Deck {
  const slide = deck.slides[match.slideIndex];
  if (!slide) return deck;
  let nextSlide: Slide = slide;
  const { target, start, end } = match;
  if (target.kind === "notes") {
    nextSlide = { ...slide, notes: `${slide.notes.slice(0, start)}${replacement}${slide.notes.slice(end)}` };
  } else if (target.kind === "frame") {
    nextSlide = {
      ...slide,
      objects: mapObjectAtPath(slide.objects, target.objectPath, (obj) => {
        if (!obj.text) return obj;
        const text: TextFrame = {
          ...obj.text,
          paragraphs: obj.text.paragraphs.map((p, idx) =>
            idx === target.paragraphIndex ? replaceInParagraph(p, start, end, replacement) : p,
          ),
        };
        return { ...obj, text };
      }),
    };
  } else {
    nextSlide = {
      ...slide,
      objects: mapObjectAtPath(slide.objects, target.objectPath, (obj) => {
        if (!obj.table) return obj;
        const table: TableData = {
          ...obj.table,
          rows: obj.table.rows.map((row, r) =>
            r === target.rowIndex
              ? {
                  ...row,
                  cells: row.cells.map((cell, c) =>
                    c === target.cellIndex
                      ? {
                          ...cell,
                          blocks: cell.blocks.map((blk, b) =>
                            b === target.blockIndex ? replaceInBlock(blk, start, end, replacement) : blk,
                          ),
                        }
                      : cell,
                  ),
                }
              : row,
          ),
        };
        return { ...obj, table };
      }),
    };
  }
  return { ...deck, slides: deck.slides.map((s, idx) => (idx === match.slideIndex ? nextSlide : s)) };
}

export function replaceAllDeckMatches(
  deck: Deck,
  query: string,
  replacement: string,
  options: ImpressFindOptions = {},
): { deck: Deck; count: number } {
  const matches = findDeckMatches(deck, query, options);
  if (matches.length === 0) return { deck, count: 0 };
  // Apply from back to front so earlier character offsets within any shared container stay valid.
  let nextDeck = deck;
  for (let i = matches.length - 1; i >= 0; i -= 1) {
    nextDeck = replaceDeckMatch(nextDeck, matches[i], replacement);
  }
  return { deck: nextDeck, count: matches.length };
}
