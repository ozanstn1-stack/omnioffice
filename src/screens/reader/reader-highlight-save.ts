import { appDataDir } from "@tauri-apps/api/path";
import { annotatePdf } from "../../lib/api";
import { suggestOutput } from "../../lib/file-tokens";
import { fileBaseName, joinPath, uid } from "../../lib/format";
import { isAndroid, publishOutputs } from "../../lib/mobile";
import {
  selectionRectsToPdfAnnotations,
  type ClientRectLike,
  type QuickAnnotateKind,
} from "../../lib/reader-highlight";
import { call } from "../../lib/typed-call";
import type { Annotation, PageGeometry } from "../../lib/types";

export interface CapturedHighlightSelection {
  page: number;
  pageRect: ClientRectLike;
  clientRects: ClientRectLike[];
}

/** Captures the active DOM selection grouped against its enclosing `[data-page]` stage. */
export function captureSelectionForHighlight(container: HTMLElement | null): CapturedHighlightSelection | null {
  if (!container || typeof window === "undefined" || typeof window.getSelection !== "function") return null;
  const selection = window.getSelection();
  if (!selection || selection.rangeCount === 0 || selection.isCollapsed) return null;
  const range = selection.getRangeAt(0);
  if (!container.contains(range.commonAncestorContainer)) return null;
  const anchorNode =
    range.startContainer.nodeType === 1 ? (range.startContainer as Element) : range.startContainer.parentElement;
  const stage = anchorNode?.closest?.("[data-page]") as HTMLElement | null;
  if (!stage) return null;
  const page = Number(stage.dataset.page);
  if (!Number.isFinite(page) || page < 1) return null;
  const pageRect = stage.getBoundingClientRect();
  const rawRects = typeof range.getClientRects === "function" ? Array.from(range.getClientRects()) : [];
  const clientRects = rawRects
    .filter((r) => r.width >= 2 && r.height >= 2)
    .map((r) => ({ left: r.left, top: r.top, width: r.width, height: r.height }));
  if (clientRects.length === 0) {
    const fallback = range.getBoundingClientRect();
    if (fallback.width >= 2 && fallback.height >= 2) {
      clientRects.push({ left: fallback.left, top: fallback.top, width: fallback.width, height: fallback.height });
    }
  }
  return clientRects.length > 0
    ? {
        page,
        pageRect: { left: pageRect.left, top: pageRect.top, width: pageRect.width, height: pageRect.height },
        clientRects,
      }
    : null;
}

/**
 * Persists a translucent highlight/underline/strike/note incrementally into a
 * suggested copy so capability-token security and digital signatures remain
 * intact on both desktop release builds and Android SAF.
 */
export async function saveQuickHighlight({
  path,
  displayName,
  password,
  geometries,
  captured,
  color,
  kind = "highlight",
  text = "",
}: {
  path: string;
  displayName: string;
  password?: string;
  geometries: readonly PageGeometry[];
  captured: CapturedHighlightSelection;
  color: string;
  kind?: QuickAnnotateKind;
  text?: string;
}): Promise<{ savedName: string; annotations: Annotation[] }> {
  const geometry = geometries.find((g) => g.page === captured.page);
  if (!geometry) throw new Error(`Missing page geometry for page ${captured.page}`);
  const annotations = selectionRectsToPdfAnnotations({
    page: captured.page,
    pageRect: captured.pageRect,
    clientRects: captured.clientRects,
    geometry,
    color,
    kind,
    text,
  });
  if (annotations.length === 0) {
    throw new Error("No highlightable text bounds found");
  }
  const jobId = uid("highlight");
  if (isAndroid()) {
    const base = joinPath(await appDataDir(), "Outputs");
    await call((c) => c.ensureDir(base)).catch(() => undefined);
    const stem = fileBaseName(displayName || path).replace(/\.[^.]+$/, "");
    const target = joinPath(base, `${stem}_highlighted.pdf`);
    const result = await annotatePdf(
      path,
      { path: target, overwrite: "unique_name" },
      annotations,
      jobId,
      password,
      true,
    );
    await publishOutputs([result.path]).catch(() => undefined);
    return { savedName: fileBaseName(result.path), annotations };
  }
  const suggestion = await suggestOutput(path, "_highlighted");
  const result = await annotatePdf(
    path,
    { path: suggestion.token || suggestion.path, overwrite: "unique_name" },
    annotations,
    jobId,
    password,
    true,
  );
  return { savedName: fileBaseName(result.path || suggestion.path), annotations };
}
