/**
 * Reader text layer and speech helpers.
 *
 * The Reader shows pages as bitmaps, so text is not selectable on its own. The
 * text layer overlays transparent boxes (one per PDF text run) on top of the
 * bitmap: the browser then handles selection, copy and accessibility for free.
 * Everything here is pure so the geometry and the speech detection can be
 * tested in jsdom without a real PDF or a real speech engine.
 */
import type { TextRunInfo } from "./api";

export interface TextLayerGeometry {
  display_width_pt: number;
  display_height_pt: number;
}

/** One positioned overlay box, in CSS pixels, over a page rendered at a width. */
export interface TextLayerItem {
  text: string;
  left: number;
  top: number;
  width: number;
  height: number;
  fontSize: number;
}

/** Strips NUL, replacement characters, BOM, and stray control codes from run text. */
function sanitizeRunText(value: string): string {
  let out = "";
  for (let i = 0; i < value.length; i += 1) {
    const code = value.charCodeAt(i);
    if (
      code <= 0x08 ||
      code === 0x0b ||
      code === 0x0c ||
      (code >= 0x0e && code <= 0x1f) ||
      code === 0x7f ||
      code === 0xfffd ||
      code === 0xfeff
    ) {
      continue;
    }
    out += value[i]!;
  }
  return out;
}

/** Computes horizontal scale factor so transparent spans match target PDF run width. */
export function computeSpanScaleX(measuredWidth: number, targetWidth: number): number {
  if (!Number.isFinite(measuredWidth) || !Number.isFinite(targetWidth) || measuredWidth <= 0 || targetWidth <= 0) {
    return 1;
  }
  const ratio = targetWidth / measuredWidth;
  if (Math.abs(ratio - 1) <= 0.02) return 1;
  const clamped = Math.min(2.5, Math.max(0.4, ratio));
  return Math.round(clamped * 10000) / 10000;
}

let measureCanvas: HTMLCanvasElement | null = null;

/** Measures rendered width in CSS pixels using sans-serif metrics, or null when unavailable. */
export function measureTextWidth(text: string, fontSizePx: number): number | null {
  if (!text || !Number.isFinite(fontSizePx) || fontSizePx <= 0 || typeof document === "undefined") {
    return null;
  }
  try {
    measureCanvas ??= document.createElement("canvas");
    const ctx = measureCanvas.getContext("2d");
    if (!ctx) return null;
    ctx.font = `${fontSizePx}px sans-serif`;
    const width = ctx.measureText(text).width;
    return Number.isFinite(width) && width > 0 ? width : null;
  } catch {
    return null;
  }
}

/**
 * Converts text runs (PDF user space, y growing upwards from the page bottom)
 * into absolutely positioned overlay boxes for a page displayed at `cssWidth`.
 */
export function textLayerItems(
  runs: readonly TextRunInfo[],
  geometry: TextLayerGeometry,
  cssWidth: number,
): TextLayerItem[] {
  const widthPt = geometry.display_width_pt || 1;
  const heightPt = geometry.display_height_pt || 1;
  const scale = cssWidth / widthPt;
  const items: TextLayerItem[] = [];
  for (const run of runs) {
    const text = sanitizeRunText(run.text);
    if (!text) continue;
    const sizePt = Math.max(1, run.fontSizePt);
    const fontSize = sizePt * scale;
    items.push({
      text,
      left: run.x * scale,
      top: (heightPt - run.y - sizePt) * scale,
      width: Math.max(1, run.widthPt) * scale,
      height: fontSize,
      fontSize,
    });
  }
  return items;
}

/**
 * The page's text as one string. Runs are joined using their vertical and
 * horizontal positions so line breaks become newlines and same-line kerning stays glued.
 */
export function pageTextFromRuns(runs: readonly TextRunInfo[]): string {
  let out = "";
  let previousEnd: number | null = null;
  let previousPage: number | null = null;
  let previousY: number | null = null;
  for (const run of runs) {
    const text = sanitizeRunText(run.text);
    if (!text) continue;
    if (out) {
      const samePage = previousPage === run.page;
      const newLine =
        !samePage || (previousY !== null && Math.abs(run.y - previousY) > Math.max(2, run.fontSizePt * 0.45));
      if (newLine) {
        out += "\n";
      } else if (previousEnd !== null && run.x - previousEnd > Math.max(1, run.fontSizePt * 0.25)) {
        out += " ";
      }
    }
    out += text;
    previousEnd = run.x + Math.max(0, run.widthPt);
    previousPage = run.page;
    previousY = run.y;
  }
  return out.trim();
}

/** The subset of `window` the speech detection reads. */
export interface SpeechWindow {
  speechSynthesis?: {
    speak?: unknown;
    cancel?: unknown;
    pause?: unknown;
    resume?: unknown;
  } | null;
  SpeechSynthesisUtterance?: unknown;
}

/**
 * True when the Web Speech synthesis API is present. The Reader disables the
 * "read aloud" controls when this is false, rather than offering a button that
 * silently does nothing.
 */
export function speechSupported(win: SpeechWindow | undefined | null): boolean {
  if (!win) return false;
  const synth = win.speechSynthesis;
  return Boolean(
    synth &&
    typeof synth.speak === "function" &&
    typeof synth.cancel === "function" &&
    typeof win.SpeechSynthesisUtterance === "function",
  );
}

/** Clamps a speech rate to the range the control offers (0.5×–2×). */
export function clampSpeechRate(rate: number): number {
  if (!Number.isFinite(rate)) return 1;
  return Math.min(2, Math.max(0.5, Math.round(rate * 10) / 10));
}
