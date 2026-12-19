import { useEffect, useMemo, useRef } from "react";
import { useT } from "../../../lib/i18n";
import type { Block, TextDocument } from "../../../lib/office-types";

export interface WriterStats {
  words: number;
  charsWithSpaces: number;
  charsNoSpaces: number;
  paragraphs: number;
  sentences: number;
  readingMinutes: number;
}

function blockTexts(blocks: readonly Block[]): string[] {
  const out: string[] = [];
  for (const block of blocks) {
    if (block.type === "paragraph") {
      out.push(block.runs.map((r) => r.text).join(""));
    } else if (block.type === "table") {
      for (const row of block.table.rows) {
        for (const cell of row.cells) {
          out.push(...blockTexts(cell.blocks));
        }
      }
    }
  }
  return out;
}

export function computeWriterStats(doc: TextDocument): WriterStats {
  const segments = blockTexts(doc.blocks);
  const full = segments.join("\n");
  const trimmed = full.trim();
  const words = trimmed ? trimmed.split(/\s+/).length : 0;
  const charsWithSpaces = segments.reduce((sum, s) => sum + s.length, 0);
  const charsNoSpaces = segments.reduce((sum, s) => sum + s.replace(/\s+/g, "").length, 0);
  const paragraphs = segments.filter((s) => s.trim().length > 0).length;
  const sentenceMatches = trimmed.match(/[.!?…]+(?:\s|$)/g);
  const sentences = trimmed ? Math.max(1, sentenceMatches?.length ?? 0) : 0;
  const readingMinutes = words > 0 ? Math.max(1, Math.ceil(words / 200)) : 0;
  return { words, charsWithSpaces, charsNoSpaces, paragraphs, sentences, readingMinutes };
}

export function WriterStatsPopover({ document, onClose }: { document: TextDocument; onClose: () => void }) {
  const t = useT();
  const stats = useMemo(() => computeWriterStats(document), [document]);
  const panelRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const onPointerDown = (event: PointerEvent) => {
      if (panelRef.current && !panelRef.current.contains(event.target as Node)) onClose();
    };
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") onClose();
    };
    window.addEventListener("pointerdown", onPointerDown);
    window.addEventListener("keydown", onKeyDown);
    return () => {
      window.removeEventListener("pointerdown", onPointerDown);
      window.removeEventListener("keydown", onKeyDown);
    };
  }, [onClose]);

  const rows: Array<[string, number | string]> = [
    [t("writer.statsWords"), stats.words],
    [t("writer.statsCharsWithSpaces"), stats.charsWithSpaces],
    [t("writer.statsCharsNoSpaces"), stats.charsNoSpaces],
    [t("writer.statsParagraphs"), stats.paragraphs],
    [t("writer.statsSentences"), stats.sentences],
    [t("writer.statsReadingTime"), t("writer.statsMinutes", { count: stats.readingMinutes })],
  ];

  return (
    <div
      ref={panelRef}
      role="dialog"
      aria-label={t("writer.statsTitle")}
      className="fixed bottom-12 left-6 z-50 w-64 rounded-xl border border-[var(--border)] bg-[var(--surface)] p-3 shadow-xl"
    >
      <div className="mb-2 flex items-center justify-between">
        <span className="text-xs font-semibold">{t("writer.statsTitle")}</span>
        <button type="button" className="text-xs muted hover:underline" onClick={onClose}>
          {t("common.close")}
        </button>
      </div>
      <dl className="space-y-1.5 text-xs">
        {rows.map(([label, value]) => (
          <div key={label} className="flex items-center justify-between gap-2">
            <dt className="muted">{label}</dt>
            <dd className="font-medium tabular-nums">{value}</dd>
          </div>
        ))}
      </dl>
    </div>
  );
}
