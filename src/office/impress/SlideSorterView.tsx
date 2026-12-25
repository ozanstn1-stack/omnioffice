import { useState, type MutableRefObject } from "react";
import { ArrowLeft, ArrowRight, Copy, Eye, EyeOff, Plus, StickyNote, Trash2 } from "lucide-react";
import { useT } from "../../lib/i18n";
import type { Deck, Slide } from "../../lib/office-types";
import type { Theme } from "./shared";
import { SlidePreview } from "./slide-view";

export interface SlideSorterViewProps {
  deck: Deck;
  theme: Theme;
  slideIndex: number;
  dropIndex: number | null;
  sorterDragRef: MutableRefObject<number | null>;
  dropIndexRef: MutableRefObject<number | null>;
  onSetDropIndex: (idx: number | null) => void;
  onSelect: (idx: number) => void;
  onOpenNormal: (idx: number) => void;
  onAdd: () => void;
  onDuplicate: (idx: number) => void;
  onDelete: (idx: number) => void;
  onMove: (from: number, to: number) => void;
  onToggleHidden: (idx: number) => void;
}

export function SlideSorterView({
  deck,
  theme,
  slideIndex,
  dropIndex,
  sorterDragRef,
  dropIndexRef,
  onSetDropIndex,
  onSelect,
  onOpenNormal,
  onAdd,
  onDuplicate,
  onDelete,
  onMove,
  onToggleHidden,
}: SlideSorterViewProps) {
  const t = useT();
  const [thumbWidth, setThumbWidth] = useState(210);
  const hiddenCount = deck.slides.filter((s: Slide) => s.hidden).length;

  return (
    <div className="flex flex-col flex-1 min-h-0" data-testid="slide-sorter-view">
      <div
        className="flex items-center gap-3 px-4 py-2 text-xs"
        style={{ borderBottom: "1px solid var(--border)" }}
      >
        <span className="font-semibold">
          {deck.slides.length} {t("impress.slides")}
          {hiddenCount > 0 ? ` · ${hiddenCount} ${t("impress.hiddenSlide")}` : ""}
        </span>
        <span className="spacer" />
        <label className="flex items-center gap-2">
          <span className="muted">{t("impress.sorterZoom")}</span>
          <input
            type="range"
            min={160}
            max={320}
            step={10}
            value={thumbWidth}
            onChange={(e) => setThumbWidth(Number(e.target.value))}
            aria-label={t("impress.sorterZoom")}
          />
        </label>
        <button type="button" className="btn btn-soft btn-sm" onClick={onAdd}>
          <Plus size={14} /> {t("impress.newSlide")}
        </button>
      </div>

      <div
        className="slide-sorter"
        style={{ gridTemplateColumns: `repeat(auto-fill, minmax(${thumbWidth + 20}px, 1fr))` }}
      >
        {deck.slides.map((candidate, index) => (
          <div
            key={candidate.id}
            className={`sorter-item${index === slideIndex ? " is-active" : ""}${
              candidate.hidden ? " is-hidden" : ""
            }${dropIndex === index ? " is-drop" : ""}`}
            data-slide-index={index}
            role="button"
            tabIndex={0}
            aria-label={`${t("impress.slide")} ${index + 1}`}
            onPointerDown={(event) => {
              if ((event.target as Element).closest("button")) return;
              event.stopPropagation();
              onSelect(index);
              sorterDragRef.current = index;
              dropIndexRef.current = index;
              onSetDropIndex(index);
            }}
            onPointerEnter={() => {
              if (sorterDragRef.current === null) return;
              dropIndexRef.current = index;
              onSetDropIndex(index);
            }}
            onDoubleClick={() => onOpenNormal(index)}
            onKeyDown={(event) => {
              if (event.key === "Enter" || event.key === " ") {
                event.preventDefault();
                onSelect(index);
              }
            }}
          >
            <div className="flex items-center justify-between w-full mb-1">
              <span className="slide-number">{index + 1}</span>
              <div className="flex items-center gap-1">
                {candidate.notes?.trim() ? (
                  <span title={t("impress.sorterNotes")} aria-label={t("impress.sorterNotes")}>
                    <StickyNote size={12} />
                  </span>
                ) : null}
                {candidate.hidden ? (
                  <span className="slide-hidden-badge" title={t("impress.hiddenSlide")}>
                    {t("impress.hiddenSlide")}
                  </span>
                ) : null}
              </div>
            </div>
            <SlidePreview deck={deck} slide={candidate} theme={theme} width={thumbWidth} />
            <div className="flex items-center justify-center gap-1 mt-1.5">
              <button
                type="button"
                className="icon-btn"
                title={t("impress.sorterMoveLeft")}
                aria-label={t("impress.sorterMoveLeft")}
                disabled={index === 0}
                onClick={() => onMove(index, index - 1)}
              >
                <ArrowLeft size={12} />
              </button>
              <button
                type="button"
                className="icon-btn"
                title={t("impress.sorterMoveRight")}
                aria-label={t("impress.sorterMoveRight")}
                disabled={index >= deck.slides.length - 1}
                onClick={() => onMove(index, index + 1)}
              >
                <ArrowRight size={12} />
              </button>
              <button
                type="button"
                className="icon-btn"
                title={t("impress.sorterDuplicate")}
                aria-label={t("impress.sorterDuplicate")}
                onClick={() => onDuplicate(index)}
              >
                <Copy size={12} />
              </button>
              <button
                type="button"
                className="icon-btn"
                title={candidate.hidden ? t("impress.sorterShow") : t("impress.sorterHide")}
                aria-label={candidate.hidden ? t("impress.sorterShow") : t("impress.sorterHide")}
                onClick={() => onToggleHidden(index)}
              >
                {candidate.hidden ? <Eye size={12} /> : <EyeOff size={12} />}
              </button>
              <button
                type="button"
                className="icon-btn"
                title={t("common.delete")}
                aria-label={t("common.delete")}
                disabled={deck.slides.length <= 1}
                onClick={() => onDelete(index)}
              >
                <Trash2 size={12} />
              </button>
            </div>
          </div>
        ))}
        <button type="button" className="btn btn-soft slide-add" onClick={onAdd}>
          <Plus size={14} /> {t("impress.newSlide")}
        </button>
      </div>
    </div>
  );
}
