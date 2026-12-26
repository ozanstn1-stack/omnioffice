import { useMemo, useState } from "react";
import { ArrowDown, ArrowUp, ChevronLeft, ChevronRight, GripVertical, X } from "lucide-react";
import type { Block } from "../../../lib/office-types";
import { useT } from "../../../lib/i18n";
import { extractOutline } from "../outline";
import type { PageLayout } from "../pagination";

export function WriterOutlinePane({
  blocks,
  pages,
  onJump,
  onMoveSection,
  onChangeLevel,
  onClose,
}: {
  blocks: Block[];
  pages: PageLayout[];
  onJump: (index: number) => void;
  onMoveSection: (fromIndex: number, toIndex: number) => void;
  onChangeLevel: (headingIndex: number, delta: -1 | 1) => void;
  onClose: () => void;
}) {
  const t = useT();
  const [query, setQuery] = useState("");
  const [dragFrom, setDragFrom] = useState<number | null>(null);
  const [dragOver, setDragOver] = useState<number | null>(null);

  const outline = useMemo(() => extractOutline(blocks, pages), [blocks, pages]);
  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    return q ? outline.filter((entry) => entry.text.toLowerCase().includes(q)) : outline;
  }, [outline, query]);

  return (
    <div className="writer-nav-pane" data-testid="writer-outline-pane">
      <div className="writer-nav-head">
        <strong>{t("writer.navigation")}</strong>
        <button type="button" className="icon-btn" aria-label={t("common.close")} onClick={onClose}>
          <X size={14} />
        </button>
      </div>
      <div style={{ padding: "6px 8px" }}>
        <input
          className="input input-sm"
          style={{ width: "100%" }}
          placeholder={t("writer.outline.search")}
          value={query}
          onChange={(e) => setQuery(e.target.value)}
        />
      </div>
      {filtered.length === 0 ? <p className="muted">{t("writer.noHeadings")}</p> : null}
      {filtered.map((entry, idx) => {
        const prev = outline[outline.indexOf(entry) - 1];
        const next = outline[outline.indexOf(entry) + 1];
        return (
          <div
            key={entry.anchor}
            draggable
            onDragStart={() => setDragFrom(entry.anchor)}
            onDragEnd={() => {
              setDragFrom(null);
              setDragOver(null);
            }}
            onDragOver={(e) => {
              e.preventDefault();
              setDragOver(entry.anchor);
            }}
            onDrop={(e) => {
              e.preventDefault();
              if (dragFrom !== null && dragFrom !== entry.anchor) {
                onMoveSection(dragFrom, entry.anchor);
              }
              setDragFrom(null);
              setDragOver(null);
            }}
            className="writer-nav-item"
            style={{
              paddingLeft: 6 + (entry.level - 1) * 10,
              display: "flex",
              alignItems: "center",
              gap: 4,
              borderTop: dragOver === entry.anchor ? "2px solid var(--accent)" : undefined,
            }}
          >
            <GripVertical size={12} className="muted" aria-hidden="true" />
            <span className="muted" style={{ fontSize: 10, minWidth: 18 }}>
              {`H${entry.level}`}
            </span>
            <button
              type="button"
              style={{
                flex: 1,
                textAlign: "left",
                background: "transparent",
                border: "none",
                color: "inherit",
                cursor: "pointer",
                overflow: "hidden",
                textOverflow: "ellipsis",
                whiteSpace: "nowrap",
              }}
              onClick={() => onJump(entry.anchor)}
            >
              {entry.text}
            </button>
            <span
              className="muted"
              style={{ fontSize: 10 }}
              title={t("writer.outline.words", { count: entry.wordCount })}
            >
              {entry.wordCount}
            </span>
            <div className="row" style={{ gap: 1 }}>
              <button
                type="button"
                className="icon-btn"
                aria-label={t("writer.outline.promote")}
                disabled={entry.level <= 1}
                onClick={() => onChangeLevel(entry.anchor, -1)}
              >
                <ChevronLeft size={11} />
              </button>
              <button
                type="button"
                className="icon-btn"
                aria-label={t("writer.outline.demote")}
                disabled={entry.level >= 6}
                onClick={() => onChangeLevel(entry.anchor, 1)}
              >
                <ChevronRight size={11} />
              </button>
              <button
                type="button"
                className="icon-btn"
                aria-label={t("writer.outline.moveUp")}
                disabled={!prev || idx === 0}
                onClick={() => {
                  if (prev) onMoveSection(entry.anchor, prev.anchor);
                }}
              >
                <ArrowUp size={11} />
              </button>
              <button
                type="button"
                className="icon-btn"
                aria-label={t("writer.outline.moveDown")}
                disabled={!next}
                onClick={() => {
                  if (next) onMoveSection(entry.anchor, next.endIndex);
                }}
              >
                <ArrowDown size={11} />
              </button>
            </div>
          </div>
        );
      })}
    </div>
  );
}
export default WriterOutlinePane;
