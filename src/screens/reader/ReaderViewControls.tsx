import {
  BookOpen,
  CaseSensitive,
  ChevronDown,
  ChevronUp,
  Columns2,
  Contrast,
  File,
  Moon,
  RotateCw,
  Sun,
} from "lucide-react";
import { IconButton } from "../../components/ui";
import { useT } from "../../lib/i18n";
import type { ReaderLayoutMode, ReaderTheme } from "../../lib/reader-search";

export function ReaderSearchControls({
  matchCase,
  onToggleMatchCase,
  matchCount,
  activeMatchIndex,
  onStepMatch,
}: {
  matchCase: boolean;
  onToggleMatchCase: () => void;
  matchCount: number;
  activeMatchIndex: number;
  onStepMatch: (delta: 1 | -1) => void;
}) {
  const t = useT();
  const displayIndex = matchCount > 0 ? activeMatchIndex + 1 : 0;
  return (
    <div className="flex items-center gap-1">
      <IconButton label={t("reader.matchCase")} onClick={onToggleMatchCase} aria-pressed={matchCase}>
        <CaseSensitive size={15} style={matchCase ? { color: "var(--accent)" } : undefined} />
      </IconButton>
      {matchCount > 0 ? (
        <>
          <IconButton label={t("reader.prevMatch")} onClick={() => onStepMatch(-1)}>
            <ChevronUp size={15} />
          </IconButton>
          <span className="text-xs muted tabular-nums px-1" data-testid="reader-match-counter">
            {t("reader.matchCounter", { current: displayIndex, total: matchCount })}
          </span>
          <IconButton label={t("reader.nextMatch")} onClick={() => onStepMatch(1)}>
            <ChevronDown size={15} />
          </IconButton>
        </>
      ) : null}
    </div>
  );
}

export function ReaderViewControls({
  theme,
  onCycleTheme,
  onRotate,
  allowSpread = false,
  layoutMode = "single",
  onToggleLayoutMode,
  coverAlone = true,
  onToggleCoverAlone,
}: {
  theme: ReaderTheme;
  onCycleTheme: () => void;
  onRotate: () => void;
  allowSpread?: boolean;
  layoutMode?: ReaderLayoutMode;
  onToggleLayoutMode?: () => void;
  coverAlone?: boolean;
  onToggleCoverAlone?: () => void;
}) {
  const t = useT();
  const themeLabel =
    theme === "night" ? t("reader.themeNight") : theme === "sepia" ? t("reader.themeSepia") : t("reader.themePaper");
  const isSpread = allowSpread && layoutMode === "spread";
  return (
    <>
      {allowSpread && onToggleLayoutMode ? (
        <IconButton
          label={isSpread ? t("reader.layoutSingle") : t("reader.layoutSpread")}
          onClick={onToggleLayoutMode}
          aria-pressed={isSpread}
        >
          {isSpread ? <File size={15} /> : <Columns2 size={15} />}
        </IconButton>
      ) : null}
      {isSpread && onToggleCoverAlone ? (
        <IconButton label={t("reader.coverAlone")} onClick={onToggleCoverAlone} aria-pressed={coverAlone}>
          <BookOpen size={15} style={coverAlone ? { color: "var(--accent)" } : undefined} />
        </IconButton>
      ) : null}
      <IconButton label={themeLabel} onClick={onCycleTheme}>
        {theme === "night" ? <Moon size={15} /> : theme === "sepia" ? <Contrast size={15} /> : <Sun size={15} />}
      </IconButton>
      <IconButton label={t("reader.rotateView")} onClick={onRotate}>
        <RotateCw size={15} />
      </IconButton>
    </>
  );
}
