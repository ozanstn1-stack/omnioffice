import assert from "node:assert/strict";
import test from "node:test";
import { PDFDocument } from "pdf-lib";
import { computeBookletOrder, imposeNupOrBooklet, readBookmarks, writeBookmarks } from "../src/lib/pdf-v21";

async function makeSamplePdf(pageCount: number): Promise<Uint8Array> {
  const doc = await PDFDocument.create();
  for (let i = 0; i < pageCount; i += 1) {
    const page = doc.addPage([400, 600]);
    page.drawText(`Page ${i + 1}`, { x: 40, y: 500, size: 18 });
  }
  return doc.save();
}

test("computeBookletOrder pads to multiples of 4 and supports LTR/RTL", () => {
  assert.deepEqual(computeBookletOrder(0), []);
  assert.deepEqual(computeBookletOrder(1, "ltr"), [null, 1, null, null]);
  assert.deepEqual(computeBookletOrder(3, "ltr"), [null, 1, 2, 3]);
  assert.deepEqual(computeBookletOrder(4, "ltr"), [4, 1, 2, 3]);
  assert.deepEqual(computeBookletOrder(4, "rtl"), [1, 4, 3, 2]);
  assert.deepEqual(computeBookletOrder(6, "ltr"), [null, 1, 2, null, 6, 3, 4, 5]);
});

test("imposeNupOrBooklet creates expected sheet counts for 2up, 4up, and booklet", async () => {
  const src = await makeSamplePdf(5);

  const twoUp = await imposeNupOrBooklet(src, {
    mode: "2up",
    orientation: "landscape",
    binding: "ltr",
    marginPt: 18,
    gutterPt: 12,
    drawBorders: true,
  });
  assert.equal((await PDFDocument.load(twoUp)).getPageCount(), 3);

  const fourUp = await imposeNupOrBooklet(src, {
    mode: "4up",
    orientation: "landscape",
    binding: "ltr",
    marginPt: 12,
    gutterPt: 8,
    drawBorders: false,
  });
  assert.equal((await PDFDocument.load(fourUp)).getPageCount(), 2);

  const booklet = await imposeNupOrBooklet(src, {
    mode: "booklet",
    orientation: "landscape",
    binding: "ltr",
    marginPt: 18,
    gutterPt: 12,
    drawBorders: true,
  });
  // 5 pages -> padded to 8 -> 4 spreads (2 duplex sheets)
  assert.equal((await PDFDocument.load(booklet)).getPageCount(), 4);
});

test("writeBookmarks and readBookmarks round-trip Turkish UTF-16BE titles and clear cleanly", async () => {
  const src = await makeSamplePdf(4);
  const initial = await readBookmarks(src);
  assert.deepEqual(initial, []);

  const input = [
    { title: "Giriş ve Özet", page: 1 },
    { title: "İşleyiş — Şartlar & Ücretler", page: 3 },
    { title: "Sonuç (İstanbul)", page: 4 },
  ];
  const saved = await writeBookmarks(src, input);
  const parsed = await readBookmarks(saved);
  assert.deepEqual(parsed, input);

  const cleared = await writeBookmarks(saved, []);
  assert.deepEqual(await readBookmarks(cleared), []);
});
