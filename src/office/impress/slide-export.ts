import type { Slide, SlideObject } from "../../lib/office-types";

function escapeXml(value: string): string {
  return value.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
}

function renderObject(obj: SlideObject): string {
  const x = Number(obj.x) || 0;
  const y = Number(obj.y) || 0;
  const w = Math.max(1, Number(obj.w) || 100);
  const h = Math.max(1, Number(obj.h) || 40);
  const fill = obj.style?.fill ? escapeXml(obj.style.fill) : "none";
  const stroke = obj.style?.stroke ? escapeXml(obj.style.stroke) : "none";
  const sw = Number(obj.style?.strokeWidthPt ?? 1) || 1;

  if (obj.kind === "image" && obj.image?.dataBase64) {
    const mime = escapeXml(obj.image.mime || "image/png");
    return `<image x="${x}" y="${y}" width="${w}" height="${h}" href="data:${mime};base64,${obj.image.dataBase64}" />`;
  }
  if (obj.kind === "line" && obj.line) {
    const x2 = Number(obj.line.x2) || x + w;
    const y2 = Number(obj.line.y2) || y;
    const lineStroke = stroke !== "none" ? stroke : "#2563eb";
    return `<line x1="${x}" y1="${y}" x2="${x2}" y2="${y2}" stroke="${lineStroke}" stroke-width="${sw}" />`;
  }
  if (obj.kind === "ellipse") {
    const shape = `<ellipse cx="${x + w / 2}" cy="${y + h / 2}" rx="${w / 2}" ry="${h / 2}" fill="${fill}" stroke="${stroke}" stroke-width="${sw}" />`;
    const lines = (obj.text?.paragraphs ?? []).map((p) => p.text ?? "").filter((line) => line.length > 0);
    const tc = escapeXml(obj.text?.color || obj.text?.paragraphs?.[0]?.color || "#0f172a");
    const fs = Number(obj.text?.sizePt || obj.text?.paragraphs?.[0]?.sizePt || 14) || 14;
    const textEl =
      lines.length > 0
        ? `<text x="${x + w / 2}" y="${y + h / 2 + fs / 3}" text-anchor="middle" font-family="sans-serif" font-size="${fs}" fill="${tc}">${lines
            .map((line, i) => `<tspan x="${x + w / 2}" dy="${i === 0 ? 0 : fs + 4}">${escapeXml(line)}</tspan>`)
            .join("")}</text>`
        : "";
    return `${shape}${textEl}`;
  }
  const shape =
    obj.kind === "rect" || obj.kind === "roundRect"
      ? `<rect x="${x}" y="${y}" width="${w}" height="${h}"${obj.kind === "roundRect" ? ' rx="10"' : ""} fill="${fill}" stroke="${stroke}" stroke-width="${sw}" />`
      : "";
  const lines = (obj.text?.paragraphs ?? []).map((p) => p.text ?? "").filter((line) => line.length > 0);
  const tc = escapeXml(obj.text?.color || obj.text?.paragraphs?.[0]?.color || "#0f172a");
  const fs = Number(obj.text?.sizePt || obj.text?.paragraphs?.[0]?.sizePt || 16) || 16;
  const align = obj.text?.align === "center" ? "middle" : obj.text?.align === "right" ? "end" : "start";
  const tx = align === "middle" ? x + w / 2 : align === "end" ? x + w - 8 : x + 8;
  const textEl =
    lines.length > 0
      ? `<text x="${tx}" y="${y + Math.max(fs + 4, h / 2 + fs / 3 - ((lines.length - 1) * (fs + 4)) / 2)}" text-anchor="${align}" font-family="sans-serif" font-size="${fs}" fill="${tc}">${lines
          .map((line, i) => `<tspan x="${tx}" dy="${i === 0 ? 0 : fs + 6}">${escapeXml(line)}</tspan>`)
          .join("")}</text>`
      : "";
  return `${shape}${textEl}`;
}

/** Converts an Impress slide into a standalone SVG string. */
export function slideToSvg(
  slide: Slide,
  widthPt = 960,
  heightPt = 540,
  extraObjects: SlideObject[] = [],
  footerText?: string,
): string {
  const bg = escapeXml(slide.background || "#ffffff");
  const body = [...extraObjects, ...(slide.objects ?? [])].map(renderObject).join("\n  ");
  const footerEl = footerText
    ? `<text x="24" y="${heightPt - 14}" font-family="sans-serif" font-size="11" fill="#64748b">${escapeXml(footerText)}</text>`
    : "";
  return [
    `<svg xmlns="http://www.w3.org/2000/svg" width="${widthPt}" height="${heightPt}" viewBox="0 0 ${widthPt} ${heightPt}">`,
    `  <rect width="${widthPt}" height="${heightPt}" fill="${bg}" />`,
    `  ${body}`,
    footerEl ? `  ${footerEl}` : "",
    `</svg>`,
  ]
    .filter(Boolean)
    .join("\n");
}

/** Triggers a browser download of the rendered slide as SVG. */
export function downloadSlideSvg(slide: Slide, fileName: string, widthPt = 960, heightPt = 540): void {
  const svg = slideToSvg(slide, widthPt, heightPt);
  const blob = new Blob([svg], { type: "image/svg+xml;charset=utf-8" });
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = fileName.endsWith(".svg") ? fileName : `${fileName}.svg`;
  a.click();
  URL.revokeObjectURL(url);
}

/** Renders the slide SVG onto an offscreen canvas and downloads it as PNG. */
export async function downloadSlidePng(slide: Slide, fileName: string, widthPt = 960, heightPt = 540): Promise<void> {
  const svg = slideToSvg(slide, widthPt, heightPt);
  const img = new Image();
  const svgUrl = `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
  await new Promise<void>((resolve, reject) => {
    img.onload = () => resolve();
    img.onerror = () => reject(new Error("Could not render slide SVG"));
    img.src = svgUrl;
  });
  const canvas = document.createElement("canvas");
  canvas.width = widthPt;
  canvas.height = heightPt;
  const ctx = canvas.getContext("2d");
  if (!ctx) throw new Error("Canvas 2D context unavailable");
  ctx.drawImage(img, 0, 0, widthPt, heightPt);
  const a = document.createElement("a");
  a.href = canvas.toDataURL("image/png");
  a.download = fileName.endsWith(".png") ? fileName : `${fileName}.png`;
  a.click();
}
