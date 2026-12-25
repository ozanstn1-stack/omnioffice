import assert from "node:assert/strict";
import { describe, it } from "node:test";
import { PDFDocument, PDFName } from "pdf-lib";
import { sanitizePdf, stampHeaderFooter } from "../src/lib/pdf-v2";

describe("Chrome Extension v2.0 operations", () => {
  it("sanitizes metadata, OpenAction, and annotations", async () => {
    const doc = await PDFDocument.create();
    doc.setTitle("Secret Title");
    doc.setAuthor("Alice");
    const page = doc.addPage([400, 600]);
    doc.catalog.set(PDFName.of("OpenAction"), doc.context.obj({ S: "JavaScript", JS: "app.alert(1)" }));
    page.node.set(PDFName.of("Annots"), doc.context.obj([doc.context.obj({ Type: "Annot", Subtype: "Text", Contents: "note" })]));
    const raw = await doc.save();

    const sanitized = await sanitizePdf(raw, {
      stripMetadata: true,
      stripAnnotations: true,
      flattenForms: false,
      stripScripts: true,
    });
    assert.equal(sanitized.removed.metadata, true);
    assert.equal(sanitized.removed.annotations, 1);
    assert.equal(sanitized.removed.scriptsRemoved, 1);

    const check = await PDFDocument.load(sanitized.bytes);
    assert.equal(check.getTitle() ?? "", "");
    assert.equal(check.getAuthor() ?? "", "");
    assert.equal(check.catalog.has(PDFName.of("OpenAction")), false);
    assert.equal(check.getPage(0).node.has(PDFName.of("Annots")), false);
  });

  it("stamps headers, footers, and Bates numbers preserving page count", async () => {
    const doc = await PDFDocument.create();
    doc.addPage([595, 842]);
    doc.addPage([595, 842]);
    const raw = await doc.save();

    const stamped = await stampHeaderFooter(raw, {
      headerLeft: "Confidential",
      headerCenter: "",
      headerRight: "",
      footerLeft: "",
      footerCenter: "Page {page} of {pages}",
      footerRight: "{bates}",
      batesPrefix: "EX-",
      batesStart: 10,
      batesDigits: 4,
      fontSize: 9,
      margin: 24,
      color: "#111111",
      pages: [],
    });
    const out = await PDFDocument.load(stamped);
    assert.equal(out.getPageCount(), 2);
    assert.ok(stamped.length > raw.length);
  });
});
