import { useCallback, useEffect, useMemo, useState } from "react";
import {
  BadgeCheck,
  BookOpen,
  CaseSensitive,
  ChevronDown,
  ChevronUp,
  Columns2,
  Contrast,
  Copy,
  ExternalLink,
  File,
  Moon,
  Pause,
  Play,
  Printer,
  RotateCw,
  Ruler,
  ScrollText,
  Share2,
  Square,
  Sun,
  Volume2,
} from "lucide-react";
import { IconButton } from "../../components/ui";
import { pageText, redactCertificateVerify, type TextRunInfo } from "../../lib/api";
import { useT } from "../../lib/i18n";
import { isAndroid, openAnyFile, printPdfOnAndroid } from "../../lib/mobile";
import { shareWithCheck } from "../../lib/presend-gate";
import type { ReaderLayoutMode, ReaderScrollMode, ReaderTheme } from "../../lib/reader-search";
import { clampSpeechRate, pageTextFromRuns } from "../../lib/reader-text";
import { reportError, useToasts } from "../../lib/store";
import { isTtsPaused, pauseTts, resumeTts, speakTts, stopTts, ttsSupported } from "../../lib/tts";
import { copyText } from "./reader-pro-helpers";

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
  scrollMode = "continuous",
  onToggleScrollMode,
  coverAlone = true,
  onToggleCoverAlone,
  measureOpen = false,
  onToggleMeasure,
}: {
  theme: ReaderTheme;
  onCycleTheme: () => void;
  onRotate: () => void;
  allowSpread?: boolean;
  layoutMode?: ReaderLayoutMode;
  onToggleLayoutMode?: () => void;
  scrollMode?: ReaderScrollMode;
  onToggleScrollMode?: () => void;
  coverAlone?: boolean;
  onToggleCoverAlone?: () => void;
  measureOpen?: boolean;
  onToggleMeasure?: () => void;
}) {
  const t = useT();
  const themeLabel =
    theme === "night" ? t("reader.themeNight") : theme === "sepia" ? t("reader.themeSepia") : t("reader.themePaper");
  const isSpread = allowSpread && layoutMode === "spread";
  const isPaged = scrollMode === "paged";
  return (
    <>
      {onToggleMeasure ? (
        <IconButton
          label={t("reader.measureToggle")}
          onClick={onToggleMeasure}
          aria-pressed={measureOpen}
          data-testid="reader-measure-toggle"
        >
          <Ruler size={15} style={measureOpen ? { color: "var(--accent)" } : undefined} />
        </IconButton>
      ) : null}
      {onToggleScrollMode ? (
        <IconButton
          label={isPaged ? t("reader.scrollContinuous") : t("reader.scrollPaged")}
          onClick={onToggleScrollMode}
          aria-pressed={isPaged}
          data-testid="reader-scroll-mode"
        >
          <ScrollText size={15} style={isPaged ? { color: "var(--accent)" } : undefined} />
        </IconButton>
      ) : null}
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

export function ReaderCertButton({ path }: { path: string }) {
  const t = useT();
  const pushToast = useToasts((s) => s.push);
  const verifyCertificate = async () => {
    try {
      const result = await redactCertificateVerify(path);
      if (!result.present) {
        pushToast({ kind: "info", title: t("reader.certificateNone") });
        return;
      }
      const id = result.certificate?.id ?? "";
      const createdAt = result.certificate?.createdAt ?? "";
      if (result.contentMatches) {
        pushToast({ kind: "success", title: t("reader.certificateOk", { id }), detail: createdAt });
      } else {
        pushToast({
          kind: "error",
          title: t("reader.certificateBad", { id }),
          detail: t("reader.certificateBadHint"),
        });
      }
    } catch (error) {
      reportError(error, t);
    }
  };
  return (
    <IconButton label={t("reader.certificate")} onClick={() => void verifyCertificate()}>
      <BadgeCheck size={15} />
    </IconButton>
  );
}

export function ReaderToolbarExtras({
  path,
  password,
  currentPage,
  currentRuns,
  docKey,
  onCopiedPage,
}: {
  path: string;
  password?: string;
  currentPage: number;
  currentRuns?: TextRunInfo[];
  docKey: string;
  onCopiedPage: (page: number | null) => void;
}) {
  const t = useT();
  const pushToast = useToasts((s) => s.push);
  const [speechRate, setSpeechRate] = useState(1);
  const [speechState, setSpeechState] = useState<"idle" | "speaking" | "paused">("idle");
  const canSpeak = useMemo(() => ttsSupported(), []);
  const stopSpeaking = useCallback(() => {
    stopTts();
    setSpeechState("idle");
  }, []);
  const speakPage = useCallback(() => {
    const text = currentRuns ? pageTextFromRuns(currentRuns) : "";
    if (!text.trim()) {
      pushToast({ kind: "info", title: t("reader.noTextLayerShort") });
      return;
    }
    void speakTts(text, {
      lang: "tr-TR",
      rate: speechRate,
      onStart: () => setSpeechState("speaking"),
      onEnd: () => setSpeechState("idle"),
      onError: () => setSpeechState("idle"),
    });
  }, [currentRuns, pushToast, speechRate, t]);
  const togglePause = useCallback(() => {
    if (isAndroid()) {
      stopSpeaking();
      return;
    }
    if (isTtsPaused()) {
      resumeTts();
      setSpeechState("speaking");
    } else {
      pauseTts();
      setSpeechState("paused");
    }
  }, [stopSpeaking]);
  useEffect(() => () => stopSpeaking(), [docKey, stopSpeaking]);

  const copyPage = async () => {
    try {
      const text = await pageText(path, currentPage, password);
      if (!text.trim()) {
        pushToast({ kind: "info", title: t("reader.noTextLayerShort") });
        return;
      }
      const ok = await copyText(text.trim());
      if (ok) {
        onCopiedPage(currentPage);
        pushToast({ kind: "success", title: t("reader.copied", { page: currentPage }) });
        setTimeout(() => onCopiedPage(null), 1800);
      }
    } catch (error) {
      reportError(error, t);
    }
  };

  return (
    <>
      {canSpeak ? (
        <>
          <select
            className="text-xs rounded border bg-transparent px-1 py-0.5"
            style={{ borderColor: "var(--border)" }}
            value={speechRate}
            onChange={(event) => setSpeechRate(clampSpeechRate(Number(event.target.value)))}
            title={t("reader.speechRate")}
            aria-label={t("reader.speechRate")}
          >
            {[0.5, 0.75, 1, 1.25, 1.5, 2].map((rate) => (
              <option key={rate} value={rate}>{`${rate}\u00d7`}</option>
            ))}
          </select>
          {speechState === "idle" ? (
            <IconButton label={t("reader.readAloud")} onClick={() => speakPage()}>
              <Volume2 size={15} />
            </IconButton>
          ) : (
            <>
              <IconButton
                label={speechState === "paused" ? t("reader.resume") : t("reader.pause")}
                onClick={() => togglePause()}
              >
                {speechState === "paused" ? <Play size={15} /> : <Pause size={15} />}
              </IconButton>
              <IconButton label={t("reader.stopReading")} onClick={() => stopSpeaking()}>
                <Square size={15} />
              </IconButton>
            </>
          )}
        </>
      ) : null}
      <IconButton label={t("reader.copyText")} onClick={() => void copyPage()}>
        <Copy size={15} />
      </IconButton>
      <IconButton label={t("reader.openExternal")} onClick={() => void openAnyFile(path).catch(() => undefined)}>
        <ExternalLink size={15} />
      </IconButton>
      {isAndroid() ? (
        <>
          <IconButton
            label={t("reader.print")}
            data-testid="reader-print-button"
            onClick={() =>
              void printPdfOnAndroid(path)
                .then((ok) => {
                  if (!ok) return openAnyFile(path);
                  return undefined;
                })
                .catch(() => undefined)
            }
          >
            <Printer size={15} />
          </IconButton>
          <IconButton
            label={t("reader.share")}
            onClick={() => void shareWithCheck(path, t("reader.share")).catch(() => undefined)}
          >
            <Share2 size={15} />
          </IconButton>
        </>
      ) : null}
    </>
  );
}
