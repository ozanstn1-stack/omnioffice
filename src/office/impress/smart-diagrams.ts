/**
 * Builds 6 Smart Diagram layouts from standard Impress SlideObject primitives
 * so PPTX, ODP, PDF, and standalone HTML5 exports all preserve them faithfully.
 */
import { uid, type SlideObject } from "../../lib/office-types";

export type SmartDiagramKind = "process" | "cycle" | "hierarchy" | "matrix" | "pyramid" | "timeline";

export interface SmartDiagramOptions {
  kind: SmartDiagramKind;
  items: string[];
  accent?: string;
  textColor?: string;
  x?: number;
  y?: number;
  w?: number;
  h?: number;
}

const DEFAULT_ACCENT = "#2563EB";
const DEFAULT_TEXT = "#FFFFFF";

function makeBox(
  kind: "rect" | "roundRect" | "ellipse",
  x: number,
  y: number,
  w: number,
  h: number,
  fill: string,
  stroke: string | null,
  label: string,
  textColor: string,
  fontSize: number,
  groupId: string,
  z: number,
): SlideObject {
  return {
    id: uid(),
    kind,
    x,
    y,
    w,
    h,
    rotation: 0,
    z,
    text: {
      paragraphs: [
        {
          text: label,
          level: 0,
          bold: true,
          italic: false,
          underline: false,
          sizePt: fontSize,
          color: textColor,
          align: "center",
          bullet: false,
          runs: [],
        },
      ],
      valign: "middle",
      font: null,
      sizePt: fontSize,
      color: textColor,
      align: "center",
    },
    image: null,
    style: {
      fill,
      stroke,
      strokeWidthPt: stroke ? 1.5 : 0,
      opacity: 1,
      cornerRadiusPt: kind === "roundRect" ? 10 : 0,
      shadow: false,
    },
    line: null,
    table: null,
    chart: null,
    groupId,
    name: `SmartDiagram-${kind}`,
  };
}

function makeLine(
  x1: number,
  y1: number,
  x2: number,
  y2: number,
  stroke: string,
  groupId: string,
  z: number,
  arrowEnd = true,
): SlideObject {
  return {
    id: uid(),
    kind: "line",
    x: x1,
    y: y1,
    w: Math.max(2, Math.abs(x2 - x1)),
    h: Math.max(2, Math.abs(y2 - y1)),
    rotation: 0,
    z,
    text: null,
    image: null,
    style: { fill: null, stroke, strokeWidthPt: 2, opacity: 1, cornerRadiusPt: 0, shadow: false },
    line: {
      x2,
      y2,
      beginArrow: false,
      endArrow: arrowEnd,
      dash: "",
      beginObject: null,
      endObject: null,
      beginSite: 0,
      endSite: 0,
    },
    table: null,
    chart: null,
    groupId,
    name: "SmartDiagram-connector",
  };
}

function tintHex(hex: string, step: number, total: number): string {
  const clean = hex.replace("#", "");
  if (!/^[0-9a-fA-F]{6}$/.test(clean)) return DEFAULT_ACCENT;
  const r = parseInt(clean.slice(0, 2), 16);
  const g = parseInt(clean.slice(2, 4), 16);
  const b = parseInt(clean.slice(4, 6), 16);
  const ratio = total <= 1 ? 0 : (step / (total - 1)) * 0.42;
  const mix = (ch: number) => Math.round(ch + (255 - ch) * ratio);
  return `#${[mix(r), mix(g), mix(b)].map((v) => v.toString(16).padStart(2, "0")).join("")}`;
}

export function buildSmartDiagram(options: SmartDiagramOptions): SlideObject[] {
  const labels = options.items
    .map((item) => item.trim())
    .filter(Boolean)
    .slice(0, 8);
  const items = labels.length > 0 ? labels : ["Step 1", "Step 2", "Step 3"];
  const accent = options.accent || DEFAULT_ACCENT;
  const textColor = options.textColor || DEFAULT_TEXT;
  const x = options.x ?? 80;
  const y = options.y ?? 140;
  const w = options.w ?? 800;
  const h = options.h ?? 300;
  const groupId = `sg-${uid()}`;
  const objects: SlideObject[] = [];
  let z = 1;
  const n = items.length;

  if (options.kind === "process") {
    const gap = 22;
    const bw = (w - gap * (n - 1)) / n;
    const bh = Math.min(120, h * 0.6);
    const by = y + (h - bh) / 2;
    items.forEach((label, i) => {
      const bx = x + i * (bw + gap);
      objects.push(
        makeBox("roundRect", bx, by, bw, bh, tintHex(accent, i, n), null, label, textColor, 14, groupId, z++),
      );
      if (i + 1 < n) {
        objects.push(makeLine(bx + bw + 2, by + bh / 2, bx + bw + gap - 2, by + bh / 2, accent, groupId, z++));
      }
    });
    return objects;
  }

  if (options.kind === "cycle") {
    const cx = x + w / 2;
    const cy = y + h / 2;
    const rx = Math.min(w * 0.36, 230);
    const ry = Math.min(h * 0.35, 115);
    const nw = 132;
    const nh = 58;
    items.forEach((label, i) => {
      const angle = (i / n) * Math.PI * 2 - Math.PI / 2;
      const nextAngle = (((i + 1) % n) / n) * Math.PI * 2 - Math.PI / 2;
      const px = cx + Math.cos(angle) * rx;
      const py = cy + Math.sin(angle) * ry;
      const nx = cx + Math.cos(nextAngle) * rx;
      const ny = cy + Math.sin(nextAngle) * ry;
      objects.push(makeLine(px, py, nx, ny, accent, groupId, z++));
      objects.push(
        makeBox(
          "ellipse",
          px - nw / 2,
          py - nh / 2,
          nw,
          nh,
          tintHex(accent, i, n),
          null,
          label,
          textColor,
          12,
          groupId,
          z++,
        ),
      );
    });
    return objects;
  }

  if (options.kind === "hierarchy") {
    const rootLabel = items[0]!;
    const children = items.slice(1);
    const rw = Math.min(240, w * 0.4);
    const rh = 64;
    const rx = x + (w - rw) / 2;
    objects.push(makeBox("roundRect", rx, y + 10, rw, rh, accent, null, rootLabel, textColor, 15, groupId, z++));
    if (children.length > 0) {
      const gap = 18;
      const cw = (w - gap * (children.length - 1)) / children.length;
      const ch = 64;
      const cy = y + h - ch - 20;
      const midY = y + 10 + rh + (cy - (y + 10 + rh)) / 2;
      objects.push(makeLine(x + w / 2, y + 10 + rh, x + w / 2, midY, accent, groupId, z++, false));
      children.forEach((label, i) => {
        const cx = x + i * (cw + gap);
        objects.push(makeLine(x + w / 2, midY, cx + cw / 2, midY, accent, groupId, z++, false));
        objects.push(makeLine(cx + cw / 2, midY, cx + cw / 2, cy, accent, groupId, z++, true));
        objects.push(
          makeBox(
            "roundRect",
            cx,
            cy,
            cw,
            ch,
            tintHex(accent, i + 1, children.length + 1),
            null,
            label,
            textColor,
            13,
            groupId,
            z++,
          ),
        );
      });
    }
    return objects;
  }

  if (options.kind === "matrix") {
    const cells = items.slice(0, 4);
    while (cells.length < 4) cells.push(`Q${cells.length + 1}`);
    const gap = 16;
    const cw = (w - gap) / 2;
    const ch = (h - gap) / 2;
    cells.forEach((label, i) => {
      const col = i % 2;
      const row = Math.floor(i / 2);
      objects.push(
        makeBox(
          "roundRect",
          x + col * (cw + gap),
          y + row * (ch + gap),
          cw,
          ch,
          tintHex(accent, i, 4),
          null,
          label,
          textColor,
          15,
          groupId,
          z++,
        ),
      );
    });
    return objects;
  }

  if (options.kind === "pyramid") {
    const gap = 10;
    const lh = (h - gap * (n - 1)) / n;
    items.forEach((label, i) => {
      const frac = 0.34 + (i / Math.max(1, n - 1)) * 0.66;
      const lw = w * frac;
      const lx = x + (w - lw) / 2;
      const ly = y + i * (lh + gap);
      objects.push(makeBox("rect", lx, ly, lw, lh, tintHex(accent, i, n), null, label, textColor, 13, groupId, z++));
    });
    return objects;
  }

  // timeline
  const axisY = y + h * 0.5;
  objects.push(makeLine(x + 20, axisY, x + w - 20, axisY, accent, groupId, z++, true));
  const stepX = n === 1 ? 0 : (w - 140) / (n - 1);
  items.forEach((label, i) => {
    const px = n === 1 ? x + w / 2 : x + 70 + i * stepX;
    const above = i % 2 === 0;
    const boxW = Math.min(160, (w - 40) / Math.max(2, n));
    const boxH = 62;
    const boxY = above ? axisY - boxH - 28 : axisY + 28;
    objects.push(makeLine(px, axisY, px, above ? boxY + boxH : boxY, accent, groupId, z++, false));
    objects.push(makeBox("ellipse", px - 9, axisY - 9, 18, 18, accent, "#FFFFFF", "", textColor, 10, groupId, z++));
    objects.push(
      makeBox(
        "roundRect",
        px - boxW / 2,
        boxY,
        boxW,
        boxH,
        tintHex(accent, i, n),
        null,
        label,
        textColor,
        12,
        groupId,
        z++,
      ),
    );
  });
  return objects;
}
