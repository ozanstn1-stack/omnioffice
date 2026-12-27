import { PDFCheckBox, PDFDocument, PDFDropdown, PDFRadioGroup, PDFTextField, PageSizes } from "pdf-lib";

export type ResizePreset = "keep" | "a4" | "letter";

export interface CropResizeOptions {
  marginPt?: { top: number; right: number; bottom: number; left: number };
  resizeTo?: ResizePreset;
}

/** Crops margins via setCropBox and optionally scales pages to standard A4 / Letter dimensions. */
export async function cropOrResizePdf(bytes: Uint8Array, options: CropResizeOptions): Promise<Uint8Array> {
  const doc = await PDFDocument.load(bytes, { ignoreEncryption: true });
  const m = options.marginPt;
  const preset = options.resizeTo ?? "keep";
  const target = preset === "a4" ? PageSizes.A4 : preset === "letter" ? PageSizes.Letter : null;

  for (const page of doc.getPages()) {
    const { width, height } = page.getSize();
    if (m) {
      const left = Math.max(0, m.left);
      const bottom = Math.max(0, m.bottom);
      const right = Math.max(0, m.right);
      const top = Math.max(0, m.top);
      const cropW = Math.max(10, width - left - right);
      const cropH = Math.max(10, height - top - bottom);
      page.setCropBox(left, bottom, cropW, cropH);
    }
    if (target) {
      const [tw, th] = target;
      const sx = tw / width;
      const sy = th / height;
      page.setSize(tw, th);
      page.scaleContent(sx, sy);
    }
  }
  return doc.save();
}

export interface PdfFormFieldInfo {
  name: string;
  kind: "text" | "checkbox" | "dropdown" | "radio";
  value: string;
  options?: string[];
}

export async function listPdfFormFields(bytes: Uint8Array): Promise<PdfFormFieldInfo[]> {
  const doc = await PDFDocument.load(bytes, { ignoreEncryption: true });
  const form = doc.getForm();
  const out: PdfFormFieldInfo[] = [];
  for (const field of form.getFields()) {
    const name = field.getName();
    if (field instanceof PDFTextField) {
      out.push({ name, kind: "text", value: field.getText() ?? "" });
    } else if (field instanceof PDFCheckBox) {
      out.push({ name, kind: "checkbox", value: field.isChecked() ? "true" : "false" });
    } else if (field instanceof PDFDropdown) {
      out.push({ name, kind: "dropdown", value: field.getSelected()[0] ?? "", options: field.getOptions() });
    } else if (field instanceof PDFRadioGroup) {
      out.push({ name, kind: "radio", value: field.getSelected() ?? "", options: field.getOptions() });
    }
  }
  return out;
}

export async function fillPdfForm(
  bytes: Uint8Array,
  values: Record<string, string>,
  flatten = false,
): Promise<Uint8Array> {
  const doc = await PDFDocument.load(bytes, { ignoreEncryption: true });
  const form = doc.getForm();
  for (const field of form.getFields()) {
    const name = field.getName();
    if (!(name in values)) continue;
    const val = values[name] ?? "";
    if (field instanceof PDFTextField) {
      field.setText(val);
    } else if (field instanceof PDFCheckBox) {
      if (val === "true" || val === "1" || val.toLowerCase() === "yes") field.check();
      else field.uncheck();
    } else if (field instanceof PDFDropdown) {
      if (val) field.select(val);
    } else if (field instanceof PDFRadioGroup) {
      if (val) field.select(val);
    }
  }
  if (flatten) {
    try {
      form.flatten();
    } catch {
      form.flatten({ updateFieldAppearances: false });
    }
    return doc.save({ updateFieldAppearances: false });
  }
  try {
    return await doc.save();
  } catch {
    return doc.save({ updateFieldAppearances: false });
  }
}

export interface PdfTextDiffResult {
  added: string[];
  removed: string[];
  unchanged: number;
}

/** Deterministic line-based text diff helper (usable both in tests and UI). */
export function comparePdfTextLines(leftText: string, rightText: string): PdfTextDiffResult {
  const leftLines = leftText
    .split(/\r?\n/)
    .map((l) => l.trim())
    .filter(Boolean);
  const rightLines = rightText
    .split(/\r?\n/)
    .map((l) => l.trim())
    .filter(Boolean);
  const leftCounts = new Map<string, number>();
  for (const line of leftLines) leftCounts.set(line, (leftCounts.get(line) ?? 0) + 1);
  const added: string[] = [];
  let unchanged = 0;
  for (const line of rightLines) {
    const c = leftCounts.get(line) ?? 0;
    if (c > 0) {
      unchanged += 1;
      leftCounts.set(line, c - 1);
    } else {
      added.push(line);
    }
  }
  const removed: string[] = [];
  for (const [line, count] of leftCounts.entries()) {
    for (let i = 0; i < count; i++) removed.push(line);
  }
  return { added, removed, unchanged };
}

export async function extractPdfAllText(bytes: Uint8Array): Promise<string> {
  const pdfjs = await import("pdfjs-dist");
  const loading = pdfjs.getDocument({ data: bytes.slice(), useSystemFonts: true });
  const doc = await loading.promise;
  try {
    const pages: string[] = [];
    for (let i = 1; i <= doc.numPages; i++) {
      const page = await doc.getPage(i);
      const tc = await page.getTextContent();
      const text = tc.items
        .map((item) => ("str" in item ? item.str : ""))
        .join(" ")
        .trim();
      pages.push(text);
    }
    return pages.join("\n");
  } finally {
    await loading.destroy();
  }
}

export async function comparePdfText(leftBytes: Uint8Array, rightBytes: Uint8Array): Promise<PdfTextDiffResult> {
  const [leftText, rightText] = await Promise.all([extractPdfAllText(leftBytes), extractPdfAllText(rightBytes)]);
  return comparePdfTextLines(leftText, rightText);
}
