import { Suspense, lazy } from "react";
import { useT } from "../../../lib/i18n";
import type { TextDocument } from "../../../lib/office-types";

const WriterStatsPopover = lazy(() => import("./WriterStatsPopover").then((m) => ({ default: m.WriterStatsPopover })));
const SymbolPickerPopover = lazy(() =>
  import("./SymbolPickerPopover").then((m) => ({ default: m.SymbolPickerPopover })),
);

/** Status bar + lazy stats/symbol popovers extracted to keep WriterEditor.tsx within size/bundle caps. */
export function WriterStatusExtras({
  document,
  words,
  characters,
  pageCount,
  zoom,
  statsOpen,
  onToggleStats,
  onCloseStats,
  symbolOpen,
  onCloseSymbol,
  onPickSymbol,
}: {
  document: TextDocument;
  words: number;
  characters: number;
  pageCount: number;
  zoom: number;
  statsOpen: boolean;
  onToggleStats: () => void;
  onCloseStats: () => void;
  symbolOpen: boolean;
  onCloseSymbol: () => void;
  onPickSymbol: (symbol: string) => void;
}) {
  const t = useT();
  return (
    <>
      <div className="editor-status">
        <button type="button" className="hover:underline" aria-label={t("writer.statsTitle")} onClick={onToggleStats}>
          {words} {t("writer.words")} · {characters} {t("writer.characters")}
        </button>
        <span>
          {pageCount} {t("writer.pages")}
        </span>
        <span className="spacer" />
        <span>{Math.round(zoom * 100)}%</span>
      </div>
      <Suspense fallback={null}>
        {statsOpen ? <WriterStatsPopover document={document} onClose={onCloseStats} /> : null}
        {symbolOpen ? <SymbolPickerPopover onPick={onPickSymbol} onClose={onCloseSymbol} /> : null}
      </Suspense>
    </>
  );
}
