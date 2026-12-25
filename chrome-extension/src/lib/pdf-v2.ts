import { PDFName, rgb, StandardFonts } from "pdf-lib";
import { loadPdf } from "./pdf";
import type { HeaderFooterOptions, SanitizeOptions } from "./types";

function parseHexColor(hex: string) {
  const clean = hex.trim().replace(/^#/, "");
  const norm = clean.length === 3 ? clean.split("").map((c) => c + c).join("") : clean;
  if (!/^[0-9a-fA-F]{6}$/.test(norm)) return rgb(0.2, 0.2, 0.2);
  return rgb(
    parseInt(norm.slice(0, 2), 16) / 255,
    parseInt(norm.slice(2, 4), 16) / 255,
    parseInt(norm.slice(4, 6), 16) / 255,
  );
}

/** Strips metadata, XMP streams, scripts, annotations, and flattens forms locally via pdf-lib. */
export async function sanitizePdf(
  bytes: Uint8Array,
  options: SanitizeOptions,
): Promise<{
  bytes: Uint8Array;
  removed: { metadata: boolean; annotations: number; formsFlattened: boolean; scriptsRemoved: number };
}> {
  const doc = await loadPdf(bytes);
  let metadata = false;
  let annotations = 0;
  let formsFlattened = false;
  let scriptsRemoved = 0;

  if (options.stripMetadata) {
    doc.setTitle("");
    doc.setAuthor("");
    doc.setSubject("");
    doc.setKeywords([]);
    doc.setCreator("");
    doc.setProducer("");
    doc.catalog.delete(PDFName.of("Metadata"));
    metadata = true;
  }

  if (options.stripScripts) {
    for (const key of ["OpenAction", "AA", "JavaScript"]) {
      const name = PDFName.of(key);
      if (doc.catalog.has(name)) {
        doc.catalog.delete(name);
        scriptsRemoved += 1;
      }
    }
    const namesDict = doc.catalog.lookup(PDFName.of("Names"));
    if (namesDict && "delete" in namesDict && typeof namesDict.delete === "function") {
      if ("has" in namesDict && typeof namesDict.has === "function" && namesDict.has(PDFName.of("JavaScript"))) {
        namesDict.delete(PDFName.of("JavaScript"));
        scriptsRemoved += 1;
      }
    }
  }

  if (options.stripAnnotations) {
    for (const page of doc.getPages()) {
      const annots = page.node.lookup(PDFName.of("Annots"));
      if (annots && "size" in annots && typeof annots.size === "function") {
        annotations += annots.size();
      }
      page.node.delete(PDFName.of("Annots"));
      page.node.delete(PDFName.of("AA"));
    }
  }

  if (options.flattenForms) {
    try {
      const form = doc.getForm();
      if (form.getFields().length > 0) {
        form.flatten();
        formsFlattened = true;
      }
    } catch {
      // No AcroForm dictionary present.
    }
  }

  const out = await doc.save({ useObjectStreams: true });
  return { bytes: out, removed: { metadata, annotations, formsFlattened, scriptsRemoved } };
}

/** Stamps headers, footers, and Bates numbers across selected pages locally. */
export async function stampHeaderFooter(
  bytes: Uint8Array,
  options: HeaderFooterOptions,
): Promise<Uint8Array> {
  const doc = await loadPdf(bytes);
  const font = await doc.embedFont(StandardFonts.Helvetica);
  const color = parseHexColor(options.color);
  const pages = doc.getPages();
  const total = pages.length;
  const targets =
    options.pages.length > 0
      ? options.pages.filter((p) => p >= 1 && p <= total)
      : pages.map((_, i) => i + 1);
  const size = Math.max(6, Math.min(36, options.fontSize || 9));
  const margin = Math.max(8, Math.min(120, options.margin || 24));
  const digits = Math.max(1, Math.min(12, Math.floor(options.batesDigits || 6)));
  const start = Math.max(0, Math.floor(options.batesStart || 1));

  const format = (tpl: string, pageNum: number, seqIdx: number) => {
    const bates = `${options.batesPrefix}${String(start + seqIdx).padStart(digits, "0")}`;
    return tpl
      .replace(/\{page\}/g, String(pageNum))
      .replace(/\{pages\}/g, String(total))
      .replace(/\{bates\}/g, bates);
  };

  targets.forEach((pageNum, seqIdx) => {
    const page = pages[pageNum - 1];
    if (!page) return;
    const { width, height } = page.getSize();
    const draw = (text: string, align: "left" | "center" | "right", y: number) => {
      const rendered = format(text, pageNum, seqIdx).trim();
      if (!rendered) return;
      const w = font.widthOfTextAtSize(rendered, size);
      const x =
        align === "left" ? margin : align === "right" ? width - margin - w : (width - w) / 2;
      page.drawText(rendered, { x: Math.max(4, x), y, size, font, color });
    };
    const topY = height - margin;
    const botY = margin - size * 0.3;
    draw(options.headerLeft, "left", topY);
    draw(options.headerCenter, "center", topY);
    draw(options.headerRight, "right", topY);
    draw(options.footerLeft, "left", botY);
    draw(options.footerCenter, "center", botY);
    draw(options.footerRight, "right", botY);
  });

  return doc.save({ useObjectStreams: true });
}
