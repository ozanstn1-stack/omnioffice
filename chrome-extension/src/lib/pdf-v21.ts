import { PDFArray, PDFDict, PDFDocument, PDFHexString, PDFName, PDFNumber, PDFRef, PDFString, rgb } from "pdf-lib";
import { loadPdf } from "./pdf";
import type { BookletNupOptions, BookmarkItem } from "./types";

/**
 * Computes saddle-stitch booklet imposition order (1-based page indices, `null` = blank).
 * Pads to a multiple of 4 so every physical sheet carries front (left, right) and back (left, right).
 */
export function computeBookletOrder(pageCount: number, binding: "ltr" | "rtl" = "ltr"): (number | null)[] {
  if (pageCount <= 0) return [];
  const padded = Math.ceil(pageCount / 4) * 4;
  const order: (number | null)[] = [];
  const sheets = padded / 4;
  const pick = (n: number): number | null => (n >= 1 && n <= pageCount ? n : null);

  for (let sheet = 0; sheet < sheets; sheet += 1) {
    const frontLeft = pick(padded - 2 * sheet);
    const frontRight = pick(1 + 2 * sheet);
    const backLeft = pick(2 + 2 * sheet);
    const backRight = pick(padded - 1 - 2 * sheet);
    if (binding === "rtl") {
      order.push(frontRight, frontLeft, backRight, backLeft);
    } else {
      order.push(frontLeft, frontRight, backLeft, backRight);
    }
  }
  return order;
}

/** Imposes pages into 2-up, 4-up, or saddle-stitch booklet spreads locally via pdf-lib. */
export async function imposeNupOrBooklet(bytes: Uint8Array, options: BookletNupOptions): Promise<Uint8Array> {
  const src = await loadPdf(bytes);
  const srcPages = src.getPages();
  if (srcPages.length === 0) return bytes;

  const out = await PDFDocument.create();
  const baseWidth = options.orientation === "landscape" ? 841.89 : 595.28;
  const baseHeight = options.orientation === "landscape" ? 595.28 : 841.89;
  const margin = Math.max(0, Math.min(72, options.marginPt || 0));
  const gutter = Math.max(0, Math.min(72, options.gutterPt || 0));

  const cols = options.mode === "4up" ? 2 : 2;
  const rows = options.mode === "4up" ? 2 : 1;
  const perSheet = cols * rows;

  const sequence: (number | null)[] =
    options.mode === "booklet"
      ? computeBookletOrder(srcPages.length, options.binding)
      : srcPages.map((_, idx) => idx + 1);

  const cellW = (baseWidth - margin * 2 - gutter * (cols - 1)) / cols;
  const cellH = (baseHeight - margin * 2 - gutter * (rows - 1)) / rows;

  const uniqueIndices = [...new Set(sequence.filter((n): n is number => n !== null).map((n) => n - 1))];
  const embedded = new Map<number, Awaited<ReturnType<typeof out.embedPage>>>();
  for (const idx of uniqueIndices) {
    const page = srcPages[idx];
    if (page) {
      embedded.set(idx, await out.embedPage(page));
    }
  }

  for (let offset = 0; offset < sequence.length; offset += perSheet) {
    const sheet = out.addPage([baseWidth, baseHeight]);
    for (let slot = 0; slot < perSheet; slot += 1) {
      const pageNum = sequence[offset + slot] ?? null;
      if (pageNum === null) continue;
      const emb = embedded.get(pageNum - 1);
      if (!emb) continue;

      const col = slot % cols;
      const row = Math.floor(slot / cols);
      const cellX = margin + col * (cellW + gutter);
      const cellY = baseHeight - margin - (row + 1) * cellH - row * gutter;

      const scale = Math.min(cellW / Math.max(1, emb.width), cellH / Math.max(1, emb.height));
      const drawW = emb.width * scale;
      const drawH = emb.height * scale;
      const drawX = cellX + (cellW - drawW) / 2;
      const drawY = cellY + (cellH - drawH) / 2;

      sheet.drawPage(emb, { x: drawX, y: drawY, width: drawW, height: drawH });
      if (options.drawBorders) {
        sheet.drawRectangle({
          x: drawX,
          y: drawY,
          width: drawW,
          height: drawH,
          borderColor: rgb(0.55, 0.58, 0.65),
          borderWidth: 0.5,
        });
      }
    }
  }

  return out.save({ useObjectStreams: true });
}

function decodePdfText(raw: unknown): string {
  if (raw instanceof PDFHexString) {
    return raw.decodeText();
  }
  if (raw instanceof PDFString) {
    return raw.decodeText();
  }
  return "";
}

function resolveDestPageNumber(item: PDFDict, pageIndexByRef: Map<string, number>): number {
  const dest = item.lookup(PDFName.of("Dest"));
  let targetArray: PDFArray | undefined;
  if (dest instanceof PDFArray) {
    targetArray = dest;
  } else {
    const action = item.lookup(PDFName.of("A"));
    if (action instanceof PDFDict) {
      const d = action.lookup(PDFName.of("D"));
      if (d instanceof PDFArray) targetArray = d;
    }
  }
  if (targetArray && targetArray.size() > 0) {
    const first = targetArray.get(0);
    if (first instanceof PDFRef) {
      const found = pageIndexByRef.get(first.toString());
      if (found) return found;
    }
  }
  return 1;
}

/** Reads top-level PDF bookmarks (`/Outlines`) including UTF-16BE Unicode titles. */
export async function readBookmarks(bytes: Uint8Array): Promise<BookmarkItem[]> {
  const doc = await loadPdf(bytes);
  const outlines = doc.catalog.lookup(PDFName.of("Outlines"));
  if (!(outlines instanceof PDFDict)) return [];

  const pageIndexByRef = new Map<string, number>();
  doc.getPages().forEach((page, idx) => {
    pageIndexByRef.set(page.ref.toString(), idx + 1);
  });

  const items: BookmarkItem[] = [];
  let cursor = outlines.lookup(PDFName.of("First"));
  const visited = new Set<object>();
  while (cursor instanceof PDFDict && !visited.has(cursor) && items.length < 500) {
    visited.add(cursor);
    const titleObj = cursor.lookup(PDFName.of("Title"));
    const title = decodePdfText(titleObj).trim();
    const page = resolveDestPageNumber(cursor, pageIndexByRef);
    if (title) items.push({ title, page });
    cursor = cursor.lookup(PDFName.of("Next"));
  }
  return items;
}

/**
 * Replaces the document's `/Outlines` bookmark tree using `PDFHexString.fromText`
 * so Turkish and other Unicode titles round-trip losslessly as UTF-16BE.
 * Passing an empty list removes `/Outlines`.
 */
export async function writeBookmarks(bytes: Uint8Array, items: BookmarkItem[]): Promise<Uint8Array> {
  const doc = await loadPdf(bytes);
  const pages = doc.getPages();
  const clean = items
    .map((item) => ({
      title: item.title.trim(),
      page: Math.max(1, Math.min(Math.max(1, pages.length), Math.floor(item.page || 1))),
    }))
    .filter((item) => item.title.length > 0);

  if (clean.length === 0 || pages.length === 0) {
    doc.catalog.delete(PDFName.of("Outlines"));
    return doc.save({ useObjectStreams: true });
  }

  const context = doc.context;
  const outlineDict = context.obj({ Type: PDFName.of("Outlines") });
  const outlineRef = context.register(outlineDict);

  const itemRefs: PDFRef[] = [];
  const itemDicts: PDFDict[] = [];
  for (const entry of clean) {
    const page = pages[entry.page - 1]!;
    const dict = context.obj({
      Title: PDFHexString.fromText(entry.title),
      Parent: outlineRef,
      Dest: context.obj([page.ref, PDFName.of("Fit")]),
    });
    const ref = context.register(dict);
    itemDicts.push(dict);
    itemRefs.push(ref);
  }

  for (let i = 0; i < itemDicts.length; i += 1) {
    if (i > 0) itemDicts[i]!.set(PDFName.of("Prev"), itemRefs[i - 1]!);
    if (i < itemDicts.length - 1) itemDicts[i]!.set(PDFName.of("Next"), itemRefs[i + 1]!);
  }

  outlineDict.set(PDFName.of("First"), itemRefs[0]!);
  outlineDict.set(PDFName.of("Last"), itemRefs[itemRefs.length - 1]!);
  outlineDict.set(PDFName.of("Count"), PDFNumber.of(itemRefs.length));
  doc.catalog.set(PDFName.of("Outlines"), outlineRef);

  return doc.save({ useObjectStreams: true });
}
