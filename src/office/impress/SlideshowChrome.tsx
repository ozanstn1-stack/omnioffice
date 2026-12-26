import { useEffect, useState, type CSSProperties } from "react";
import { CircleDot, Eraser, Pause, PenLine, Play, Pointer, RotateCcw, Smartphone, Trash2 } from "lucide-react";
import { ToolButton } from "../office-ui";
import { useT } from "../../lib/i18n";
import type { Deck, Slide, SlideObject } from "../../lib/office-types";
import { formatClock } from "./selection";
import type { Theme } from "./shared";
import { SlidePreview } from "./slide-view";

export type ShowTool = "pointer" | "laser" | "pen" | "eraser";
export type ScreenShade = "none" | "black" | "white";

const PANEL_STYLE: CSSProperties = {
  width: 340,
  minWidth: 320,
  maxHeight: "100%",
  overflow: "auto",
  display: "flex",
  flexDirection: "column",
  gap: 10,
  padding: 12,
  borderRadius: 10,
  background: "rgba(15, 23, 42, 0.94)",
  color: "#E2E8F0",
};

function formatWallClock(now: Date): string {
  const hh = String(now.getHours()).padStart(2, "0");
  const mm = String(now.getMinutes()).padStart(2, "0");
  return `${hh}:${mm}`;
}

/** The presenter's side panel during a show: clock, timer controls, shades, notes zoom, quick jump. */
export function PresenterPanel({
  deck,
  slide,
  nextSlide,
  slideIndex = 0,
  theme,
  objectStyle,
  elapsedMs,
  timerPaused = false,
  screenShade = "none",
  onTogglePause,
  onResetTimer,
  onToggleShade,
  onJumpSlide,
  onOpenRemote,
  onPrevious,
  onNext,
}: {
  deck: Deck;
  slide: Slide;
  nextSlide: Slide | undefined;
  slideIndex?: number;
  theme: Theme;
  objectStyle: (object: SlideObject) => CSSProperties | undefined;
  elapsedMs: number;
  timerPaused?: boolean;
  screenShade?: ScreenShade;
  onTogglePause?: () => void;
  onResetTimer?: () => void;
  onToggleShade?: (shade: Exclude<ScreenShade, "none">) => void;
  onJumpSlide?: (index: number) => void;
  onOpenRemote?: () => void;
  onPrevious: () => void;
  onNext: () => void;
}) {
  const t = useT();
  const [notesFontSize, setNotesFontSize] = useState(13);
  const [wallTime, setWallTime] = useState(() => formatWallClock(new Date()));

  useEffect(() => {
    const id = window.setInterval(() => setWallTime(formatWallClock(new Date())), 30_000);
    return () => window.clearInterval(id);
  }, []);

  const total = Math.max(1, deck.slides.length);
  const progressPct = Math.round(((slideIndex + 1) / total) * 100);

  return (
    <aside className="presenter-panel" style={PANEL_STYLE}>
      <div className="row" style={{ justifyContent: "space-between", alignItems: "center" }}>
        <strong>{t("impress.presenterView")}</strong>
        <span className="muted" style={{ fontVariantNumeric: "tabular-nums", fontSize: 12 }}>
          {wallTime}
        </span>
      </div>
      <div className="row" style={{ alignItems: "center", gap: 6 }}>
        <span style={{ fontVariantNumeric: "tabular-nums", fontSize: 18, fontWeight: 600 }}>
          {formatClock(elapsedMs)}
        </span>
        <span className="spacer" />
        {onOpenRemote ? (
          <button
            type="button"
            className="btn btn-soft"
            style={{ padding: "2px 6px" }}
            aria-label={t("impress.remoteButton")}
            onClick={onOpenRemote}
          >
            <Smartphone size={13} />
          </button>
        ) : null}
        {onTogglePause ? (
          <button
            type="button"
            className="btn btn-soft"
            style={{ padding: "2px 6px" }}
            aria-label={timerPaused ? t("impress.timerResume") : t("impress.timerPause")}
            onClick={onTogglePause}
          >
            {timerPaused ? <Play size={13} /> : <Pause size={13} />}
          </button>
        ) : null}
        {onResetTimer ? (
          <button
            type="button"
            className="btn btn-soft"
            style={{ padding: "2px 6px" }}
            aria-label={t("impress.timerReset")}
            onClick={onResetTimer}
          >
            <RotateCcw size={13} />
          </button>
        ) : null}
      </div>
      {onToggleShade ? (
        <div className="row" style={{ gap: 6 }}>
          <button
            type="button"
            className={`btn ${screenShade === "black" ? "btn-primary" : "btn-soft"}`}
            style={{ flex: 1, fontSize: 11 }}
            onClick={() => onToggleShade("black")}
          >
            {t("impress.blackoutKey")}
          </button>
          <button
            type="button"
            className={`btn ${screenShade === "white" ? "btn-primary" : "btn-soft"}`}
            style={{ flex: 1, fontSize: 11 }}
            onClick={() => onToggleShade("white")}
          >
            {t("impress.whiteoutKey")}
          </button>
        </div>
      ) : null}
      <div aria-label={t("impress.slideProgress")}>
        <div style={{ height: 4, borderRadius: 2, background: "rgba(255,255,255,0.16)", overflow: "hidden" }}>
          <div style={{ width: `${progressPct}%`, height: "100%", background: "#38bdf8" }} />
        </div>
      </div>
      <div>
        <h4>{t("impress.currentSlide")}</h4>
        <SlidePreview deck={deck} slide={slide} theme={theme} width={280} objectStyle={objectStyle} />
      </div>
      {nextSlide ? (
        <div>
          <h4>{t("impress.nextSlide")}</h4>
          <SlidePreview deck={deck} slide={nextSlide} theme={theme} width={280} />
        </div>
      ) : null}
      <div>
        <div className="row" style={{ justifyContent: "space-between", alignItems: "center" }}>
          <h4>{t("impress.notes")}</h4>
          <div className="row" style={{ gap: 4 }}>
            <button
              type="button"
              className="btn btn-soft"
              style={{ fontSize: 11, padding: "1px 6px" }}
              aria-label={t("impress.notesSmaller")}
              onClick={() => setNotesFontSize((s) => Math.max(11, s - 2))}
            >
              A-
            </button>
            <button
              type="button"
              className="btn btn-soft"
              style={{ fontSize: 11, padding: "1px 6px" }}
              aria-label={t("impress.notesLarger")}
              onClick={() => setNotesFontSize((s) => Math.min(24, s + 2))}
            >
              A+
            </button>
          </div>
        </div>
        <div
          data-testid="presenter-notes"
          style={{ whiteSpace: "pre-wrap", fontSize: notesFontSize, opacity: 0.92, lineHeight: 1.45 }}
        >
          {slide.notes || "—"}
        </div>
      </div>
      {onJumpSlide && deck.slides.length > 1 ? (
        <div className="row" style={{ flexWrap: "wrap", gap: 4 }} data-testid="presenter-quick-jump">
          {deck.slides.map((entry, idx) => (
            <button
              key={entry.id || idx}
              type="button"
              className={`btn ${idx === slideIndex ? "btn-primary" : "btn-soft"}`}
              style={{ fontSize: 11, padding: "2px 7px" }}
              onClick={() => onJumpSlide(idx)}
            >
              {idx + 1}
            </button>
          ))}
        </div>
      ) : null}
      <div className="row">
        <button type="button" className="btn btn-soft" onClick={onPrevious}>
          ‹ {t("impress.previous")}
        </button>
        <button type="button" className="btn btn-soft" onClick={onNext}>
          {t("impress.next")} ›
        </button>
      </div>
    </aside>
  );
}

const TOOLS: { id: ShowTool; icon: typeof Pointer; titleKey: string }[] = [
  { id: "pointer", icon: Pointer, titleKey: "impress.pointer" },
  { id: "laser", icon: CircleDot, titleKey: "impress.laserPointer" },
  { id: "pen", icon: PenLine, titleKey: "impress.pen" },
  { id: "eraser", icon: Eraser, titleKey: "impress.eraser" },
];

/** The show's navigation bar: previous/next, slide counter, presenter toggle, ink tools, close. */
export function SlideshowNav({
  index,
  count,
  presenter,
  tool,
  onTool,
  onPrevious,
  onNext,
  onTogglePresenter,
  onClearInk,
  onClose,
}: {
  index: number;
  count: number;
  presenter: boolean;
  tool: ShowTool;
  onTool: (tool: ShowTool) => void;
  onPrevious: () => void;
  onNext: () => void;
  onTogglePresenter: () => void;
  onClearInk: () => void;
  onClose: () => void;
}) {
  const t = useT();
  return (
    <div
      className="slideshow-nav"
      role="presentation"
      onClick={(event) => event.stopPropagation()}
      style={presenter ? { position: "static" } : undefined}
    >
      <button type="button" className="btn btn-soft" onClick={onPrevious}>
        ‹
      </button>
      <span>
        {index + 1} / {count}
      </span>
      <button type="button" className="btn btn-soft" onClick={onNext}>
        ›
      </button>
      <button type="button" className="btn btn-soft" onClick={onTogglePresenter}>
        {t("impress.presenterView")}
      </button>
      <div className="slideshow-tools" role="toolbar" aria-label={t("impress.showTools")}>
        {TOOLS.map(({ id, icon: Icon, titleKey }) => (
          <ToolButton
            key={id}
            icon={<Icon size={14} />}
            title={t(titleKey)}
            active={tool === id}
            onClick={() => onTool(id)}
          />
        ))}
        <ToolButton icon={<Trash2 size={14} />} title={t("impress.clearInk")} onClick={onClearInk} />
      </div>
      <button type="button" className="btn btn-soft" onClick={onClose}>
        {t("common.close")}
      </button>
    </div>
  );
}
