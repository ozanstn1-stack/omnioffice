import assert from "node:assert/strict";
import { describe, it } from "node:test";
import { PDFDocument } from "pdf-lib";
import { trExt } from "../src/lib/i18n";
import { comparePdfTextLines, cropOrResizePdf, fillPdfForm, listPdfFormFields } from "../src/lib/pdf-v22";

describe("Chrome extension v2.2.0 operations", () => {
  it("crops margins and resizes pages to A4", async () => {
    const doc = await PDFDocument.create();
    doc.addPage([400, 500]);
    const input = await doc.save();

    const cropped = await cropOrResizePdf(input, {
      marginPt: { top: 20, right: 20, bottom: 20, left: 20 },
      resizeTo: "a4",
    });
    const out = await PDFDocument.load(cropped);
    const { width, height } = out.getPage(0).getSize();
    assert.ok(Math.abs(width - 595.28) < 1);
    assert.ok(Math.abs(height - 841.89) < 1);
  });

  it("lists, fills, and flattens AcroForm fields", async () => {
    const doc = await PDFDocument.create();
    const page = doc.addPage([400, 400]);
    const form = doc.getForm();
    const nameField = form.createTextField("fullName");
    nameField.addToPage(page, { x: 20, y: 300, width: 200, height: 24 });
    const agreeBox = form.createCheckBox("agree");
    agreeBox.addToPage(page, { x: 20, y: 260, width: 18, height: 18 });
    const template = await doc.save();

    const listed = await listPdfFormFields(template);
    assert.equal(listed.length, 2);

    const filled = await fillPdfForm(template, { fullName: "Ayşe Yılmaz", agree: "true" }, false);
    const reread = await listPdfFormFields(filled);
    assert.equal(reread.find((f) => f.name === "fullName")?.value, "Ayşe Yılmaz");
    assert.equal(reread.find((f) => f.name === "agree")?.value, "true");

    const flattened = await fillPdfForm(template, { fullName: "Flat User", agree: "false" }, true);
    const afterFlat = await listPdfFormFields(flattened);
    assert.equal(afterFlat.length, 0);
  });

  it("computes deterministic PDF text line diffs and resolves EN/TR labels", () => {
    const diff = comparePdfTextLines("line one\nline two\nshared", "line one\nshared\nline three");
    assert.deepEqual(diff.added, ["line three"]);
    assert.deepEqual(diff.removed, ["line two"]);
    assert.equal(diff.unchanged, 2);
    assert.equal(trExt("tr", "compare"), "PDF Karşılaştır");
    assert.equal(trExt("en", "compare"), "Compare PDFs");
  });
});
